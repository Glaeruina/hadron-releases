//! Le lecteur d'une animation de cellules (NANR), comme celui de la NitroSystem que le jeu
//! utilise : `AnimCellTickCore` (`0x0209D338`), `AnimCellReachEnd` (`0x0209D514`),
//! `AnimCellLoop` (`0x0209D240`) `[CRA][code lu ; CONFIRMÉ EXP-067]`, avec l'aller-retour.
//!
//! Image : un flip-book. Chaque page reste un certain nombre d'images. À chaque tour, on donne
//! au lecteur un coup de pouce (sa vitesse) ; quand le temps de la page est écoulé, il tourne
//! la page. Au bout de la séquence : il s'arrête, ou repart du début (boucle), ou, en
//! aller-retour, change de sens et revient feuilleter à l'envers jusqu'à la première page.
//!
//! Seul le temps compte ici (quelle page est ouverte, le lecteur allumé ou non) : ce que la
//! page dessine reste au client. Le lecteur du HUD (`hadron_client::cell_anim`) fait la même
//! chose sans l'aller-retour, jamais vu au combat.

/// Une séquence : la durée de chaque page (en images), son mode de lecture et sa page de
/// reprise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellSequence {
    pub durations: Vec<u16>,
    /// 1 une fois, 2 en boucle, 3 aller-retour une fois, 4 aller-retour en boucle.
    pub mode: u8,
    pub loop_start: usize,
}

/// Un lecteur (`AnimCtrl`, 0x2C octets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPlayer {
    /// La page ouverte (`+0x00`, ici son rang ; peut sortir de la séquence pendant un pas, elle
    /// y est ramenée à la fin).
    pub page: i32,
    /// Le temps passé sur la page (`+0x0C`, fx32 : `0x1000` = une image).
    pub time: i32,
    /// La vitesse (`+0x10`, fx32) : 2,0 pour la fenêtre et la plaque de la carte.
    pub speed: i32,
    /// Allumé (`+0x08`).
    pub active: bool,
    /// Le sens (`+0x04`) : vrai quand le lecteur va à l'envers de sa vitesse.
    pub reverse: bool,
    /// Le mode imposé (`+0x14`, 0 : celui de la séquence).
    pub forced_mode: u8,
}

impl CellPlayer {
    /// Un lecteur posé sur la première page, allumé, à la vitesse `speed`.
    pub fn started(speed: i32) -> Self {
        Self {
            page: 0,
            time: 0,
            speed,
            active: true,
            reverse: false,
            forced_mode: 0,
        }
    }

    /// Le mode de lecture qui compte : l'imposé, sinon celui de la séquence.
    fn mode(&self, seq: &CellSequence) -> u8 {
        if self.forced_mode == 0 {
            seq.mode
        } else {
            self.forced_mode
        }
    }

    /// Vrai si le lecteur avance vers les pages basses : son sens égale le signe de sa vitesse
    /// (le jeu compare `reverse` à « vitesse > 0 »).
    fn backwards(&self) -> bool {
        (self.speed > 0) == self.reverse
    }

    /// Un pas de `by` (fx32 ; `AnimCellAdvance` donne 1,0) ; rend vrai si une page a tourné.
    pub fn tick(&mut self, seq: &CellSequence, by: i32) -> bool {
        if !self.active || seq.durations.is_empty() {
            return false;
        }
        let delta = ((i64::from(self.speed) * i64::from(by) + 0x800) >> 12) as i32;
        self.time += delta.wrapping_abs();
        let mut turned = false;
        loop {
            let duration = i32::from(seq.durations[self.page as usize]) << 12;
            if !self.active || self.time < duration {
                break;
            }
            self.time -= duration;
            turned = true;
            let backwards = self.backwards();
            self.page += if backwards { -1 } else { 1 };
            let past_end = if backwards {
                self.page < seq.loop_start as i32
            } else {
                self.page >= seq.durations.len() as i32
            };
            if past_end {
                self.reach_end(seq);
            }
        }
        turned
    }

    /// Le bout de la séquence (`AnimCellReachEnd`) : en aller-retour, le sens se retourne, et
    /// seul le retour au début finit la séquence ; une séquence finie reprend (boucle) ou
    /// s'éteint ; puis la page est ramenée dans la séquence.
    fn reach_end(&mut self, seq: &CellSequence) {
        let mode = self.mode(seq);
        let finished = if mode == 3 || mode == 4 {
            self.reverse = !self.reverse;
            self.page < seq.loop_start as i32
        } else {
            true
        };
        if finished {
            if mode == 2 || mode == 4 {
                // `AnimCellLoop` : la dernière page si l'on va à l'envers, sinon la page de
                // reprise ; temps nul.
                // Le pas de temps nul qu'`AnimCellLoop` refait ensuite n'est pas refait : il ne
                // tourne qu'une page de durée nulle, et aucune séquence en boucle de la ROM
                // n'en a (NANR et NMAR, test `rom_2d::looped_with_a_zero_page`).
                self.page = if self.backwards() {
                    seq.durations.len() as i32 - 1
                } else {
                    seq.loop_start as i32
                };
                self.time = 0;
            } else {
                self.active = false;
            }
        }
        self.page = self.page.clamp(0, seq.durations.len() as i32 - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La plaque du nom « hero » (`name/hero.lz`, `anim.NANR`) : 9 pages d'une image, une fois.
    fn plate() -> CellSequence {
        CellSequence {
            durations: vec![1; 9],
            mode: 1,
            loop_start: 0,
        }
    }

    /// Le cadre d'une liste de deux choix (`scenario/msg_menu.lz`, séquence 0).
    fn frame() -> CellSequence {
        CellSequence {
            durations: vec![2, 2, 4, 4, 2, 2, 2],
            mode: 1,
            loop_start: 0,
        }
    }

    /// Les tours (à 2,0, un pas de 1,0 par tour) jusqu'à l'extinction.
    fn tours_until_off(p: &mut CellPlayer, seq: &CellSequence) -> usize {
        (1..100)
            .find(|_| {
                p.tick(seq, 0x1000);
                !p.active
            })
            .expect("s'éteint")
    }

    #[test]
    fn the_plate_and_the_frame_open_in_five_and_nine_steps() {
        let mut p = CellPlayer::started(0x2000);
        assert_eq!(tours_until_off(&mut p, &plate()), 5);
        assert_eq!(p.page, 8, "éteint sur la dernière page");
        let mut f = CellPlayer::started(0x2000);
        assert_eq!(tours_until_off(&mut f, &frame()), 9);
    }

    #[test]
    fn a_forced_back_and_forth_plays_the_sequence_backwards_then_stops_on_the_first_page() {
        let seq = plate();
        let mut p = CellPlayer::started(0x2000);
        tours_until_off(&mut p, &seq);
        // Ce que fait le jeu à la fin de l'apparition : aller-retour imposé, rallumé.
        p.forced_mode = 3;
        p.active = true;
        let mut pages = Vec::new();
        while p.active {
            p.tick(&seq, 0x1000);
            pages.push(p.page);
        }
        // L'aller a laissé 1 image de temps sur la page 8 : au premier pas (1 + 2 images), la
        // page 8 tourne vers 9, le bout retourne le sens (page ramenée à 8), puis 7 et 6 ;
        // ensuite deux pages par tour, et le pas qui passe sous la page 0 éteint le lecteur.
        assert_eq!(pages, [6, 4, 2, 0, 0]);
        assert!(!p.reverse, "le sens revient à l'endroit au bout du retour");
    }

    #[test]
    fn a_loop_starts_again_from_its_loop_page() {
        let seq = CellSequence {
            durations: vec![1, 1, 1],
            mode: 2,
            loop_start: 1,
        };
        let mut p = CellPlayer::started(0x1000);
        let pages: Vec<i32> = (0..5)
            .map(|_| {
                p.tick(&seq, 0x1000);
                p.page
            })
            .collect();
        assert_eq!(pages, [1, 2, 1, 2, 1]);
    }
}
