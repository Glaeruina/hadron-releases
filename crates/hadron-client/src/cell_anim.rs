//! Le lecteur d'une animation de cellules NANR, comme celui du jeu (le contrôleur d'animation
//! de la NitroSystem : `AnimCellStep` `0x0209E940`, `0x0209D338`, `0x0209D514`, `0x0209EA00`)
//! `[CRA][code lu, CONFIRMÉ EXP-042]` (objets du HUD relevés à chaque tour, `banner_probe.lua`).
//!
//! Image : un flip-book. La séquence est la liste des pages (une cellule, une durée, parfois une
//! place, une rotation, des échelles) ; le lecteur retient la page ouverte et depuis combien de
//! temps. À chaque tour, on lui donne un coup de pouce (sa vitesse) ; quand le temps de la page
//! est écoulé, il tourne la page, et recopie ce qu'elle dit dans sa « fiche d'élément », celle
//! que le dessin lira. Arrivé à la dernière page d'une séquence jouée une fois, il s'éteint.
//!
//! Les temps sont en `fx32` (`0x1000` = une image de 1/60 s), comme les durées du NANR une fois
//! décalées de 12 bits.

use hadron_formats::{FrameElement, PlayMode, Sequence};

/// Ce que la page ouverte demande de dessiner (la fiche d'élément, objet `+0x38` à `+0x4A`) :
/// la cellule, et la place, la rotation, les échelles de la page (identité si la page n'en
/// donne pas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// N° de la cellule dans le NCER.
    pub cell: u16,
    /// Échelles (`+0x3C`, `+0x40`, fx32 : `0x1000` = 1).
    pub scale_x: i32,
    pub scale_y: i32,
    /// Place (`+0x44`, `+0x46`, pixels, comptés depuis le centre (128, 98) au dessin).
    pub x: i16,
    pub y: i16,
    /// Rotation (`+0x48`, 65 536 = un tour).
    pub rotation: u16,
}

impl Placement {
    /// La fiche d'une page : remise à l'identité, puis ce que la page porte (`0x0209EA00` :
    /// `0x0209E4DC` identité ; translation seule pour les pages « Translation » ; échelles,
    /// rotation et translation pour les pages « Srt »).
    fn of(element: FrameElement) -> Self {
        let mut p = Placement {
            cell: element.cell(),
            scale_x: 0x1000,
            scale_y: 0x1000,
            x: 0,
            y: 0,
            rotation: 0,
        };
        match element {
            FrameElement::Index { .. } => {}
            FrameElement::Translation { x, y, .. } => (p.x, p.y) = (x, y),
            FrameElement::Srt { srt, .. } => {
                (p.scale_x, p.scale_y) = (srt.scale_x, srt.scale_y);
                p.rotation = srt.rotation;
                (p.x, p.y) = (srt.x, srt.y);
            }
        }
        p
    }
}

/// Un lecteur (l'objet de 0x54 octets du HUD).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellAnimation {
    /// La séquence jouée (`+0x18`).
    sequence: Sequence,
    /// La page ouverte (`+0x00`, ici son numéro dans la séquence).
    pub frame: usize,
    /// Le temps passé sur cette page (`+0x0C`, fx32).
    pub time: i32,
    /// La vitesse (`+0x10`, fx32) : `AnimCellSetSpeed` ; 2,0 pour le HUD.
    pub speed: i32,
    /// Allumé (`+0x08`) : seul un lecteur allumé avance et se dessine.
    pub active: bool,
    /// La fiche d'élément, recopiée de la page à chaque changement de page.
    pub placement: Placement,
}

impl CellAnimation {
    /// Un lecteur posé sur la première page de `sequence`, sa fiche remplie, éteint, à la
    /// vitesse 1,0 (état relevé juste avant le premier départ : page 0, temps 0, fiche de la
    /// page 0).
    pub fn new(sequence: &Sequence) -> Self {
        let placement = sequence
            .frames
            .first()
            .map_or(Placement::of(FrameElement::Index { cell: 0 }), |f| {
                Placement::of(f.element)
            });
        Self {
            sequence: sequence.clone(),
            frame: 0,
            time: 0,
            speed: 0x1000,
            active: false,
            placement,
        }
    }

    /// Remet le lecteur dans son état de départ (première page, éteint), comme à la création
    /// du HUD d'un nouveau combat.
    pub fn rewind(&mut self) {
        *self = Self::new(&self.sequence);
    }

    /// Allume le lecteur à la vitesse `speed` (`+8` ← 1, `AnimCellSetSpeed`), comme
    /// `HudStartAnim`.
    pub fn start(&mut self, speed: i32) {
        self.active = true;
        self.speed = speed;
    }

    /// Va à la page `k` avec un temps nul, si elle existe (`0x0209D31C`). La fiche n'est
    /// **pas** recopiée : elle reste celle de la page d'avant jusqu'au prochain changement de
    /// page `[CRA][CONFIRMÉ EXP-042]` (READY au tour 3575 de la scène `rien`).
    pub fn set_frame(&mut self, k: usize) {
        if k < self.sequence.frames.len() {
            self.frame = k;
            self.time = 0;
        }
    }

    /// La durée de la page ouverte, en fx32.
    fn duration(&self) -> i32 {
        i32::from(self.sequence.frames[self.frame].duration) << 12
    }

    /// Un tour (`AnimCellAdvance` : `AnimCellStep(objet, 1,0)`) :
    /// 1. éteint : rien ;
    /// 2. le temps avance de |vitesse × 1,0| (arrondi au plus proche) ;
    /// 3. tant que le lecteur est allumé et que le temps atteint la durée de la page : temps
    ///    − durée, page suivante (plusieurs pages d'un coup si elles sont courtes) ; passé la
    ///    dernière page, la règle de fin ([`CellAnimation::reach_end`]) ;
    /// 4. si la page a changé, sa fiche est recopiée.
    ///
    /// Rend vrai si la page a tourné.
    pub fn tick(&mut self) -> bool {
        self.step(0x1000)
    }

    /// `AnimCellStep(objet, by)` : comme [`CellAnimation::tick`], le temps avançant de
    /// |vitesse × `by`| (fx32). Rend vrai si la page a tourné.
    pub fn step(&mut self, by: i32) -> bool {
        if !self.active || self.sequence.frames.is_empty() {
            return false;
        }
        let delta = ((i64::from(self.speed) * i64::from(by) + 0x800) >> 12) as i32;
        self.time += delta.wrapping_abs();
        let mut changed = false;
        while self.active && self.time >= self.duration() {
            self.time -= self.duration();
            changed = true;
            // Vitesse positive, sans lecture à l'envers (les séquences jouées une fois ou en
            // boucle) : vers l'avant. Les allers-retours ne sont pas faits (jamais vus).
            self.frame += 1;
            if self.frame >= self.sequence.frames.len() {
                self.reach_end();
            }
        }
        if changed {
            self.placement = Placement::of(self.sequence.frames[self.frame].element);
        }
        changed
    }

    /// La séquence jouée.
    pub fn sequence(&self) -> &Sequence {
        &self.sequence
    }

    /// Passé la dernière page (`0x0209D514`) : une séquence en boucle repart à sa page
    /// `loop_start` avec un temps nul (`0x0209D240`) ; les autres s'éteignent (`+8` ← 0) ;
    /// puis la page est ramenée dans la séquence (la dernière). Les allers-retours (modes 3
    /// et 4, qui retournent le sens) ne sont pas faits `[INCONNU : jamais vus dans le HUD]`.
    fn reach_end(&mut self) {
        match self.sequence.play_mode {
            PlayMode::ForwardLoop => {
                self.frame = usize::from(self.sequence.loop_start);
                self.time = 0;
            }
            PlayMode::Forward | PlayMode::PingPong | PlayMode::PingPongLoop => {
                self.active = false;
            }
        }
        self.frame = self.frame.min(self.sequence.frames.len() - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hadron_formats::{ElementKind, Frame};

    /// Une séquence « cellule × durée » jouée une fois.
    fn sequence(pages: &[(u16, u16)], play_mode: PlayMode) -> Sequence {
        Sequence {
            kind: 1,
            element: ElementKind::Index,
            play_mode,
            loop_start: 0,
            frames: pages
                .iter()
                .map(|&(cell, duration)| Frame {
                    duration,
                    element: FrameElement::Index { cell },
                })
                .collect(),
        }
    }

    #[test]
    fn a_page_lasts_its_duration_at_two_frames_per_turn() {
        // « 3, 2, 1 » : 15 images chacun ; à 2,0 par tour, la page tourne au 8ᵉ tour, et il
        // reste 1,0 (comme le relevé : temps 0x1000 sur la page suivante).
        let mut a = CellAnimation::new(&sequence(&[(86, 15), (85, 15)], PlayMode::Forward));
        a.start(0x2000);
        for _ in 0..7 {
            a.tick();
        }
        assert_eq!((a.frame, a.time), (0, 0xE000));
        a.tick();
        assert_eq!((a.frame, a.time, a.placement.cell), (1, 0x1000, 85));
    }

    #[test]
    fn short_pages_are_skipped_two_at_a_time() {
        let mut a = CellAnimation::new(&sequence(
            &[(1, 1), (2, 1), (3, 1), (4, 9)],
            PlayMode::Forward,
        ));
        a.start(0x2000);
        a.tick();
        assert_eq!((a.frame, a.time, a.placement.cell), (2, 0, 3));
    }

    #[test]
    fn a_forward_sequence_turns_off_on_its_last_page() {
        let mut a = CellAnimation::new(&sequence(&[(1, 2), (2, 4)], PlayMode::Forward));
        a.start(0x2000);
        a.tick();
        a.tick();
        assert!(a.active);
        a.tick();
        assert!(!a.active);
        assert_eq!((a.frame, a.placement.cell), (1, 2));
        a.tick();
        assert_eq!(a.time, 0);
    }

    #[test]
    fn a_loop_restarts_with_no_time_left() {
        let mut a = CellAnimation::new(&sequence(&[(90, 40), (91, 40)], PlayMode::ForwardLoop));
        a.start(0x2000);
        for _ in 0..40 {
            a.tick();
        }
        assert!(a.active);
        assert_eq!((a.frame, a.time, a.placement.cell), (0, 0, 90));
    }

    #[test]
    fn jumping_to_a_page_keeps_the_old_placement() {
        let mut a = CellAnimation::new(&sequence(&[(1, 9), (2, 9), (3, 9)], PlayMode::Forward));
        a.start(0x2000);
        a.set_frame(2);
        assert_eq!((a.frame, a.time, a.placement.cell), (2, 0, 1));
        a.set_frame(7);
        assert_eq!(a.frame, 2);
    }
}
