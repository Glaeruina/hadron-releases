//! Le générateur aléatoire du combat, reproduit au bit près (EXP-015, H-012 confirmée).
//!
//! Image : un nombre secret (l'**état**) qu'on brasse à chaque tirage avec toujours le même
//! calcul. Même nombre de départ (la **graine**) = même suite de tirages.
//!
//! En vrai : générateur congruentiel linéaire 32 bits de main (`0x0203FF74`), même recette
//! que `MATH_Rand16` du NitroSDK :
//! `x = x × 0x5D588B65 + 0x269EC3` (modulo 2³²), puis `((x >> 16) × max) >> 16`.
//!
//! Différence voulue avec le jeu : chez lui l'état est **global** (`0x020C85B0`) ; ici c'est
//! une valeur qu'on range dans l'état du combat. Rien de caché, donc rien qui puisse avancer
//! dans notre dos.

/// Multiplicateur écrit par la graine (`0x0203FFC8`), relu à chaque tirage.
const MULTIPLIER: u32 = 0x5D58_8B65;
/// Additif écrit par la graine.
const INCREMENT: u32 = 0x0026_9EC3;

/// Le générateur du jeu : un seul nombre de 32 bits, l'état `x`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rand {
    state: u32,
}

impl Rand {
    /// Pose la graine (comme `0x0203FFC8`) : l'état prend directement sa valeur.
    ///
    /// Sert aussi à repartir d'un état relevé en jeu : graine et état ont la même forme.
    pub const fn from_seed(seed: u32) -> Self {
        Self { state: seed }
    }

    /// L'état courant, sans le changer (comme `0x0203FFB8`). C'est ce que le jeu lit pour
    /// fabriquer la graine d'un combat (EXP-015).
    pub const fn state(&self) -> u32 {
        self.state
    }

    /// Un tirage (comme `0x0203FF74`) : un nombre de `0` à `max − 1`, ou de `0` à `0xFFFF` si
    /// `max` vaut 0.
    ///
    /// `max` est un `u32` comme le registre du jeu : au-delà de `0x10000`, le produit fait le
    /// tour des 32 bits chez lui aussi (cas jamais relevé ; 6144 au plus dans EXP-015).
    pub fn draw(&mut self, max: u32) -> u16 {
        // Brasser : multiplier puis ajouter, en laissant déborder (« compteur kilométrique »).
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
        // Les 16 bits du haut : les mieux mélangés.
        let high = self.state >> 16;
        let value = if max == 0 {
            high
        } else {
            // Règle de trois : high / 65536 = résultat / max.
            high.wrapping_mul(max) >> 16
        };
        // Le jeu garde 16 bits (lsl #16 puis lsr #16) : on coupe pareil, exprès.
        value as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_zero_gives_the_increment() {
        // x = 0 × mul + 0x269EC3 ; les 16 bits du haut valent 0x26 = 38.
        let mut rand = Rand::from_seed(0);
        assert_eq!(rand.draw(0), 0x26);
        assert_eq!(rand.state(), 0x0026_9EC3);
    }

    #[test]
    fn matches_a_draw_seen_in_game() {
        // Premier tirage du journal d'EXP-015 : max 6144, état 0xDDC87DC6.
        let mut rand = Rand::from_seed(0xDDC8_7DC6);
        assert_eq!(rand.draw(6144), 0x0C9E);
        assert_eq!(rand.state(), 0x869A_BFE1);
    }

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rand::from_seed(0x989A_737A);
        let mut b = a.clone();
        let first: Vec<u16> = (0..1000).map(|_| a.draw(100)).collect();
        let second: Vec<u16> = (0..1000).map(|_| b.draw(100)).collect();
        assert_eq!(first, second);
    }

    #[test]
    fn draws_stay_below_max() {
        let mut rand = Rand::from_seed(1);
        for max in 1..=300 {
            assert!(u32::from(rand.draw(max)) < max);
        }
    }

    #[test]
    fn reading_the_state_does_not_draw() {
        let mut rand = Rand::from_seed(42);
        let before = rand.state();
        let _ = rand.state();
        assert_eq!(rand.state(), before);
        rand.draw(10);
        assert_ne!(rand.state(), before);
    }
}
