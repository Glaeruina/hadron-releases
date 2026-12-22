//! Les touches, telles que le combat les voit (EXP-016, H-029 confirmée).
//!
//! Image : à chaque lecture, le jeu prend une photo de la manette. En comparant avec la photo
//! précédente, il sait ce qui vient d'être enfoncé et ce qui vient d'être lâché.
//!
//! En vrai : `0x02027F30` lit `(KEYINPUT | XY) ^ 0x2FFF` (1 = enfoncé) et range trois masques
//! de 16 bits : appuyées (`tenues & !avant`), relâchées (`avant & !tenues`), tenues.

use std::ops::{BitAnd, BitOr, Not};

/// Un ensemble de boutons : un bit par bouton, dans l'ordre de la DS.
///
/// Newtype (comme `Fx32`) : un `u16` étiqueté, impossible à confondre avec un nombre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Buttons(u16);

impl Buttons {
    /// Aucun bouton.
    pub const NONE: Self = Self(0);
    /// Bits 0 à 9 : registre `KEYINPUT` `[DS][SOURCE GBATEK]`.
    pub const A: Self = Self(1 << 0);
    pub const B: Self = Self(1 << 1);
    pub const SELECT: Self = Self(1 << 2);
    pub const START: Self = Self(1 << 3);
    pub const RIGHT: Self = Self(1 << 4);
    pub const LEFT: Self = Self(1 << 5);
    pub const UP: Self = Self(1 << 6);
    pub const DOWN: Self = Self(1 << 7);
    pub const R: Self = Self(1 << 8);
    pub const L: Self = Self(1 << 9);
    /// Bits 10 et 11 : X et Y, recopiés par l'ARM7 en mémoire partagée `[DS][SOURCE GBATEK]`.
    pub const X: Self = Self(1 << 10);
    pub const Y: Self = Self(1 << 11);
    /// Tous les bits que la lecture du combat garde (`0x2FFF`) : les 12 boutons et le bit 13
    /// de la mémoire partagée (sens `[INCONNU]` ; jamais vu à 1).
    pub const MASK: u16 = 0x2FFF;

    /// Un masque relevé en jeu (journal, replay). Les bits hors de [`Buttons::MASK`] sont
    /// écartés, comme le fait le jeu.
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits & Self::MASK)
    }

    /// Le masque brut.
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Vrai si **tous** les boutons de `other` sont dans `self`.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

// `A | B` : les deux boutons ensemble.
impl BitOr for Buttons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

// `a & b` : les boutons communs.
impl BitAnd for Buttons {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

// `!a` : tous les autres boutons (dans le masque du jeu seulement).
impl Not for Buttons {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::MASK)
    }
}

/// Une configuration des touches (une ligne de `GameKeyConfigTable`) : 12 paires (bouton de la
/// manette, touche du jeu). *System* en offre cinq, TYPE-A à TYPE-E ; la sixième, celle de la
/// main gauche au Garage, échange les deux côtés de la console (A et droite, B et bas, X et haut,
/// Y et gauche, L et R) `[CRA][code lu ; CONFIRMÉ EXP-074]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyConfig(pub [(u16, u16); 12]);

impl KeyConfig {
    /// Le rang de la configuration de la main gauche (`OptionsGarageHandGet` : 5).
    pub const LEFT_HAND: usize = 5;

    /// `GameKeyButtons` : les touches du jeu des boutons `pad` tenus.
    pub fn game_keys(&self, pad: u16) -> u16 {
        self.0
            .iter()
            .filter(|(button, _)| button & pad != 0)
            .fold(0, |acc, (_, key)| acc | key)
    }

    /// `PadToGameKeys`, l'autre sens : les boutons des touches du jeu `keys`. Chaque paire
    /// efface sa touche de ce qui est déjà rendu : deux boutons tenus ensemble peuvent n'en
    /// rendre qu'un, comme au jeu.
    pub fn pad_buttons(&self, keys: u16) -> u16 {
        self.0
            .iter()
            .filter(|(_, key)| key & keys != 0)
            .fold(0, |acc, (button, key)| (acc & !key) | button)
    }
}

/// TYPE-A : chaque bouton est sa propre touche.
impl Default for KeyConfig {
    fn default() -> Self {
        Self(std::array::from_fn(|k| (1 << k, 1 << k)))
    }
}

/// Ce qu'une lecture de la manette range pour le pas suivant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    /// Enfoncés au moment de la lecture.
    pub held: Buttons,
    /// Enfoncés maintenant mais pas à la lecture précédente (« tout juste appuyés »).
    pub pressed: Buttons,
    /// Enfoncés à la lecture précédente mais plus maintenant.
    pub released: Buttons,
    /// Le stylet est posé sur l'écran tactile au moment de la lecture. Pas un mot du jeu :
    /// il sert à calculer [`Pad::touched`] à la lecture suivante.
    pub touching: bool,
    /// Le stylet **vient** de toucher l'écran : le 3ᵉ mot de `ReadCombatPad` (`[où + 8]`,
    /// rendu par `0x0203E4D4`, toujours 0 couvercle fermé), recopié en `S + 0x3AC4` ; il ne
    /// vaut 1 qu'à une lecture, même stylet tenu `[CRA][CONFIRMÉ EXP-032]` (relevé 1 : stylet
    /// tenu 4 images, une seule lecture à 1). Déclenche la Fusion pure (`hadron_sim::soul`).
    pub touched: bool,
}

impl Pad {
    /// Une nouvelle lecture : `now` = touches tenues à cet instant ; la lecture précédente
    /// est `self`.
    pub fn read(self, now: Buttons) -> Self {
        self.read_with(now, false)
    }

    /// Comme [`Pad::read`], avec le stylet : `touching` = posé sur l'écran à cet instant.
    pub fn read_with(self, now: Buttons, touching: bool) -> Self {
        let before = self.held;
        Self {
            held: now,
            pressed: now & !before,
            released: before & !now,
            touching,
            touched: touching && !self.touching,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_is_an_edge() {
        // Stylet posé deux lectures de suite : « vient de toucher » à la première seulement
        // (EXP-032, relevé 1) ; levé puis reposé : de nouveau.
        let pad = Pad::default().read_with(Buttons::NONE, true);
        assert!(pad.touched);
        let pad = pad.read_with(Buttons::NONE, true);
        assert!(!pad.touched && pad.touching);
        let pad = pad
            .read_with(Buttons::NONE, false)
            .read_with(Buttons::NONE, true);
        assert!(pad.touched);
        // `read` lève le stylet.
        assert!(!pad.read(Buttons::A).touching);
    }

    #[test]
    fn press_hold_release() {
        let pad = Pad::default().read(Buttons::A);
        assert_eq!(pad.pressed, Buttons::A);
        // A toujours tenu : plus « tout juste appuyé ».
        let pad = pad.read(Buttons::A | Buttons::B);
        assert_eq!(pad.pressed, Buttons::B);
        assert_eq!(pad.held, Buttons::A | Buttons::B);
        // A lâché.
        let pad = pad.read(Buttons::B);
        assert_eq!(pad.released, Buttons::A);
        assert_eq!(pad.pressed, Buttons::NONE);
    }

    #[test]
    fn a_press_between_two_reads_is_lost() {
        // Le jeu ne regarde qu'à chaque lecture : rien entre les deux.
        let pad = Pad::default().read(Buttons::NONE).read(Buttons::NONE);
        assert_eq!(pad.pressed, Buttons::NONE);
    }

    #[test]
    fn a_key_config_translates_both_ways() {
        let plain = KeyConfig::default();
        assert_eq!(plain.game_keys(0x0FFF), 0x0FFF);
        assert_eq!(plain.pad_buttons(0x0A05), 0x0A05);
        // X et A échangés.
        let mut swapped = plain;
        (swapped.0[0].1, swapped.0[10].1) = (0x400, 0x001);
        assert_eq!(swapped.game_keys(0x401 | 0x10), 0x411);
        assert_eq!(swapped.game_keys(0x001), 0x400);
        assert_eq!(swapped.pad_buttons(0x400), 0x001);
        // Les deux tenus : la seconde paire efface le bouton rendu par la première.
        assert_eq!(swapped.pad_buttons(0x401), 0x400);
    }

    #[test]
    fn bits_outside_the_mask_are_dropped() {
        assert_eq!(Buttons::from_bits(0xFFFF).bits(), Buttons::MASK);
        assert_eq!((!Buttons::NONE).bits(), Buttons::MASK);
        assert!(Buttons::from_bits(0x0401).contains(Buttons::X | Buttons::A));
    }
}
