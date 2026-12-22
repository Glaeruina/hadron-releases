//! Les réacteurs d'un Robo : la flamme sous ses pieds pendant un airdash, un double saut, une
//! transformation, un tir ou une visée de bombe en l'air (Phase 9, sous-étape 5, EXP-050).
//!
//! Image : un variateur de lumière. À chaque pas, le Robo dit « allumé » ou « éteint » (la
//! cible) ; la puissance ne saute pas d'un coup, elle monte ou descend d'un cran par pas. Tant
//! qu'elle n'est pas nulle, la flamme est dessinée : son animation joue l'allumage pendant la
//! montée, tourne en boucle à pleine puissance, et joue l'extinction pendant la descente.
//!
//! Ce que fait le jeu `[CRA][code lu ; EXP-050]` (objet des réacteurs `S + 0x38A8`) :
//! - au début d'`UpdateRobo`, la cible `+0x10` = 0 (`0x020F50D4`) ; certaines branches de la
//!   machine à états la mettent à `0x5000` (`0x020F15B8`) ;
//! - vers la fin d'`UpdateRobo` (`0x020F98E4`), `PowerApproach` (`0x020F15C4`) : la puissance
//!   `+0x14` s'approche de la cible d'un cran (`0x1000`), et la rejoint si l'écart est plus
//!   petit qu'un cran ; si elle n'est pas nulle, l'image de l'animation (`[+0x8C]`) devient :
//!   la puissance en montée, `0xF000` − la puissance en descente, `0x5000` + (compteur mod 5)
//!   à la cible ; le compteur `u16 +0x04` gagne 1 à chaque appel ;
//! - le dessin du Robo (`0x020FA7E4` → `0x020F1554`) dessine le modèle sur les cases 28 puis
//!   27 si la puissance n'est pas nulle.

/// La cible des réacteurs allumés (`0x5000` : 5,0).
pub const LIT: i32 = 0x5000;

/// Un cran de puissance (1,0).
const STEP: i32 = 0x1000;

/// Les réacteurs d'un Robo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Jets {
    /// La cible (`+0x10`) : [`LIT`] ou 0.
    pub target: i32,
    /// La puissance (`+0x14`).
    pub power: i32,
    /// Le compteur de pas (`u16 +0x04`).
    pub counter: u16,
    /// L'image de l'animation (`fx32`), écrite quand la puissance n'est pas nulle ; l'appelant
    /// la ramène à 0 si elle dépasse la longueur de l'animation (`0x020F1660`).
    pub frame: i32,
}

impl Jets {
    /// Le pas des réacteurs (`PowerApproach`) : `lit` dit si une branche de la machine à états
    /// les a allumés à ce pas.
    pub fn step(&mut self, lit: bool) {
        self.target = if lit { LIT } else { 0 };
        if self.power > self.target {
            self.power -= STEP;
        }
        if self.power < self.target {
            self.power += STEP;
        }
        if (self.power - self.target).abs() < STEP {
            self.power = self.target;
        }
        if self.power != 0 {
            self.frame = if self.power == self.target {
                (i32::from(self.counter % 5) << 12) + LIT
            } else if self.power > self.target {
                0xF000 - self.power
            } else {
                self.power
            };
        }
        self.counter = self.counter.wrapping_add(1);
    }

    /// L'image à dessiner à ce pas, si les réacteurs sont dessinés (puissance non nulle).
    pub fn drawn(&self) -> Option<i32> {
        (self.power != 0).then_some(self.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un airdash de 8 pas : l'allumage (images 1 à 4), la boucle (5 à 9), puis l'extinction
    /// (11 à 14), et plus rien.
    #[test]
    fn the_jets_light_loop_and_fade() {
        let mut jets = Jets::default();
        let frames: Vec<Option<i32>> = (0..14)
            .map(|k| {
                jets.step(k < 8);
                jets.drawn().map(|f| f >> 12)
            })
            .collect();
        assert_eq!(
            frames,
            [
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(9),
                Some(5),
                Some(6),
                Some(7),
                Some(11),
                Some(12),
                Some(13),
                Some(14),
                None,
                None
            ]
        );
    }
}
