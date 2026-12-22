//! Le métronome des pas, pour le client (ADR-0009). La simulation, elle, ne connaît pas le
//! temps : elle fait un pas quand on le lui demande.
//!
//! Image : un métronome qui bat 29,91 fois par seconde. Le client lui dit « il s'est passé
//! tant de temps » ; il répond « fais 0, 1 ou 2 pas ».
//!
//! En vrai : une image de DS dure 560 190 cycles d'une horloge à 33 513 982 Hz
//! `[DS][SOURCE GBATEK]` (355 points × 263 lignes × 6 cycles), soit 59,8261 images par
//! seconde ; un pas de combat = 2 images (EXP-008). On compte le temps **total** en
//! nanosecondes et on en déduit le nombre total de pas dus, en entiers : aucune erreur
//! d'arrondi ne s'accumule, même après des heures.

use std::time::Duration;

/// Fréquence de l'horloge de la DS (ARM7), en hertz `[DS][SOURCE GBATEK]`.
pub const DS_CLOCK_HZ: u128 = 33_513_982;
/// Cycles de cette horloge par image `[DS][SOURCE GBATEK]`.
pub const CYCLES_PER_FRAME: u128 = 355 * 263 * 6;
/// Images par pas de combat `[CRA][CONFIRMÉ EXP-008]`.
pub const FRAMES_PER_STEP: u128 = 2;

const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// Compte les pas dus depuis le départ.
#[derive(Clone, Debug, Default)]
pub struct StepClock {
    elapsed: Duration,
    steps_done: u64,
}

impl StepClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Le temps a avancé de `dt` : rend le nombre de pas à faire maintenant (souvent 0 ou 1,
    /// davantage si le client a pris du retard).
    pub fn advance(&mut self, dt: Duration) -> u64 {
        self.elapsed += dt;
        let due = steps_in(self.elapsed);
        let now = due - self.steps_done;
        self.steps_done = due;
        now
    }

    /// Le temps écoulé tombe-t-il dans la **seconde** image DS du pas en cours ? Un pas dure
    /// [`FRAMES_PER_STEP`] images ; la 2D d'un pas n'arrive à l'écran qu'à sa seconde image, la
    /// première montrant encore celle du pas d'avant `[CRA][CONFIRMÉ EXP-051]`.
    pub fn second_frame(&self) -> bool {
        frames_in(self.elapsed) > FRAMES_PER_STEP as u64 * self.steps_done
    }
}

/// Nombre d'images DS entières contenues dans une durée.
pub fn frames_in(elapsed: Duration) -> u64 {
    let cycles = elapsed.as_nanos() * DS_CLOCK_HZ;
    let per_frame = NANOS_PER_SECOND * CYCLES_PER_FRAME;
    u64::try_from(cycles / per_frame).expect("des milliards d'années de combat")
}

/// Nombre de pas entiers contenus dans une durée.
pub fn steps_in(elapsed: Duration) -> u64 {
    // pas = secondes × horloge / (cycles par image × images par pas), tout en entiers.
    let cycles = elapsed.as_nanos() * DS_CLOCK_HZ;
    let per_step = NANOS_PER_SECOND * CYCLES_PER_FRAME * FRAMES_PER_STEP;
    u64::try_from(cycles / per_step).expect("des milliards d'années de combat")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Juste après un pas, la première image ; une image DS plus tard, la seconde.
    #[test]
    fn the_second_frame_of_a_step() {
        let frame = Duration::from_nanos(
            u64::try_from(NANOS_PER_SECOND * CYCLES_PER_FRAME / DS_CLOCK_HZ + 1).unwrap(),
        );
        let mut clock = StepClock::new();
        assert_eq!(clock.advance(frame * 2), 1);
        assert!(!clock.second_frame());
        assert_eq!(clock.advance(frame), 0);
        assert!(clock.second_frame());
        assert_eq!(clock.advance(frame), 1);
        assert!(!clock.second_frame());
    }

    #[test]
    fn one_minute_is_about_1795_steps() {
        // 60 s × 59,8261 / 2 = 1794,78 : 1794 pas entiers.
        assert_eq!(steps_in(Duration::from_secs(60)), 1794);
    }

    #[test]
    fn small_ticks_do_not_drift() {
        // Une heure par tranches de 1/144 s (écran à 144 Hz) = une heure d'un coup.
        let mut clock = StepClock::new();
        let tick = Duration::from_nanos(1_000_000_000 / 144);
        let total: u64 = (0..144 * 3600).map(|_| clock.advance(tick)).sum();
        assert_eq!(total, steps_in(tick * 144 * 3600));
        assert_eq!(total, 107_686); // 3600 × 29,913 = 107 686,9
    }

    #[test]
    fn a_late_client_gets_several_steps() {
        let mut clock = StepClock::new();
        assert_eq!(clock.advance(Duration::from_millis(10)), 0);
        assert_eq!(clock.advance(Duration::from_millis(100)), 3);
    }
}
