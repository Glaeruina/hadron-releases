//! La vibration de la manette (Phase 13, étape 13.3 ; amélioration PC `rumble`), d'après les
//! motifs du Rumble Pak que le jeu prépare pour chaque Robo (`RumblePatternsInit`) et joue
//! (`RumblePlay`) `[CRA][code lu ; jamais observé : Rumble Pak absent des relevés]` :
//! - seul le Robo du joueur de la console vibre (son drapeau `Robo + 0xAAC` levé au montage du
//!   combat) ;
//! - le motif 0 à chaque tir : salve du pistolet (`UpdateGun`, après le son 0x12), bombe
//!   (`BombCall`, 0x18), pod (`LaunchPod`, 0x1C) ;
//! - le motif 2 à chaque perte de PV (`UpdateRobo`, debout ou à terre ; aucun son ne
//!   l'accompagne).
//!
//! Un motif est la fiche d'impulsions du SDK (`VIB_StartPulse`) : nombre d'impulsions, pause,
//! six durées de marche, six d'arrêt, répétitions, en dixièmes de milliseconde (`t × 0x82EA /
//! 0x280` tics à 523 656 tics par seconde, `[DS][code lu]`). Le Rumble Pak est un vibreur à
//! impulsions : plus la marche est longue, plus le coup est fort (au plus 15). Une manette a
//! des moteurs à vitesse réglable : on rend la force par `marche / 15` et la durée par celle du
//! motif entier (notre traduction, pas une mesure).
//!
//! Image : on lit, à chaque tour, le carnet des sons et les PV de notre Robo, et on en déduit
//! quand le jeu aurait fait vibrer sa cartouche.

use hadron_sim::sound::{RoboSound, SoundRequest};

/// Une fiche d'impulsions du jeu (seuls les champs dont on se sert).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// Impulsions par répétition.
    pub pulses: u32,
    /// Durée de marche et d'arrêt de chaque impulsion (toutes égales dans ces motifs), et la
    /// pause après la dernière ; en dixièmes de milliseconde.
    pub on: u32,
    pub off: u32,
    pub rest: u32,
    pub repeats: u32,
}

/// Le motif 0 (un tir) : 2 impulsions de 0,4 ms, arrêts de 2,6 ms, pause de 50 ms, 3 fois.
pub const FIRE: Pattern = Pattern {
    pulses: 2,
    on: 4,
    off: 0x1A,
    rest: 500,
    repeats: 3,
};

/// Le motif 2 (des dégâts) : 2 impulsions de 1,5 ms (le plus fort permis), arrêts de 1,5 ms,
/// pause de 50 ms, 3 fois.
pub const HIT: Pattern = Pattern {
    pulses: 2,
    on: 0xF,
    off: 0xF,
    rest: 500,
    repeats: 3,
};

impl Pattern {
    /// La force, de 0 à `u16::MAX` : la marche sur le plus long permis (15).
    pub fn magnitude(&self) -> u16 {
        (u32::from(u16::MAX) * self.on.min(15) / 15) as u16
    }

    /// La force au niveau `level` du réglage `rumble_strength` (1 faible : la moitié, 2 moyen :
    /// la force du motif, 3 fort : 1,8 fois ; bornée au maximum de la manette).
    pub fn magnitude_at(&self, level: u8) -> u16 {
        let factor = [0.5, 1.0, 1.8][usize::from(level.clamp(1, 3)) - 1];
        (f32::from(self.magnitude()) * factor).min(f32::from(u16::MAX)) as u16
    }

    /// La durée du motif entier, en millisecondes (les impulsions et leur pause, répétées).
    pub fn millis(&self) -> u32 {
        let once = self.pulses * self.on + (self.pulses - 1) * self.off + self.rest;
        (once * self.repeats).div_ceil(10)
    }
}

/// Ce qui fait vibrer : les PV de notre Robo au tour d'avant.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rumble {
    last_hp: Option<i32>,
}

impl Rumble {
    /// Un tour : `hp`, les PV de notre Robo s'il combat (`None` hors d'un combat, ou dans une
    /// démo : personne ne tient la manette) ; `sounds`, les demandes de son du tour. Rend le
    /// motif que le jeu aurait joué ; un seul par tour, les dégâts d'abord (notre choix : un
    /// `VIB_StartPulse` arrête celui en cours, l'ordre des deux dans le tour `[INCONNU]`).
    pub fn tour(&mut self, hp: Option<i32>, sounds: &[SoundRequest]) -> Option<Pattern> {
        let last = std::mem::replace(&mut self.last_hp, hp);
        let hp = hp?;
        if last.is_some_and(|last| hp < last) {
            return Some(HIT);
        }
        let fired = sounds.iter().any(|request| {
            matches!(
                request,
                SoundRequest::Play {
                    robo: 0,
                    sound: RoboSound::GunVolley | RoboSound::BombFire | RoboSound::PodFire,
                }
            )
        });
        fired.then_some(FIRE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_follow_the_game_tables() {
        // 3 × (2 × 0,4 + 2,6 + 50) = 160,2 ms ; 3 × (2 × 1,5 + 1,5 + 50) = 163,5 ms.
        assert_eq!(FIRE.millis(), 161);
        assert_eq!(HIT.millis(), 164);
        assert_eq!(HIT.magnitude(), u16::MAX);
        assert_eq!(FIRE.magnitude(), 17476);
        assert_eq!(FIRE.magnitude_at(1), 8738);
        assert_eq!(FIRE.magnitude_at(3), 31456);
        assert_eq!(HIT.magnitude_at(3), u16::MAX, "bornée");
    }

    #[test]
    fn our_shots_and_our_losses_rumble_not_the_foe() {
        let mut r = Rumble::default();
        let shot = |robo| SoundRequest::Play {
            robo,
            sound: RoboSound::GunVolley,
        };
        // Hors d'un combat : rien, même avec un tir dans le carnet.
        assert_eq!(r.tour(None, &[shot(0)]), None);
        // Premier tour du combat : pas de PV d'avant, pas de dégâts.
        assert_eq!(r.tour(Some(1000), &[]), None);
        assert_eq!(
            r.tour(Some(1000), &[shot(1)]),
            None,
            "le tir de l'adversaire"
        );
        assert_eq!(r.tour(Some(1000), &[shot(0)]), Some(FIRE));
        assert_eq!(
            r.tour(Some(950), &[shot(0)]),
            Some(HIT),
            "les dégâts l'emportent"
        );
        assert_eq!(r.tour(Some(950), &[]), None);
        // Un nouveau combat (PV remontés) : pas de dégâts.
        assert_eq!(r.tour(None, &[]), None);
        assert_eq!(r.tour(Some(1000), &[]), None);
    }
}
