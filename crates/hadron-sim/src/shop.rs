//! Les boutiques de l'aventure (`ShopOpen`, cas 6 de `GameFlowLoop`) `[CRA][code lu ; CONFIRMÉ
//! EXP-073]` : la boutique de pièces (genre 0, `PartsShopRun`) et la boutique d'objets (genre 1,
//! `ItemShopRun` : les boîtes de dioramas).
//!
//! Image : un comptoir. Le vendeur ouvre sa vitrine (un fondu), on se promène entre les rayons
//! avec la croix, A choisit, une question confirme l'achat, B recule ; l'argent baisse et la pièce
//! rejoint la collection. Un tour toutes les deux images (`FrameEnd(2)`), et chaque tour reçoit sa
//! durée en images (`FramesSinceLastTick`) : les fondus avancent plus vite quand un tour dure plus.

pub mod items;
pub mod parts;

/// Les touches lues par les boutiques (`g_pad + 2` appuyées, ou leur répétition).
pub mod keys {
    pub const A: u16 = 0x0001;
    pub const B: u16 = 0x0002;
    pub const RIGHT: u16 = 0x0010;
    pub const LEFT: u16 = 0x0020;
    pub const UP: u16 = 0x0040;
    pub const DOWN: u16 = 0x0080;
    pub const R: u16 = 0x0100;
}

/// Les sons communs demandés (`SoundCommonSePlay(1, n)`).
pub mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
    /// L'achat d'une pièce.
    pub const BUY_PART: u8 = 0x11;
    /// L'achat d'une boîte de diorama.
    pub const BUY_BOX: u8 = 0x13;
    /// L'achat refusé (pas assez d'argent, case vendue).
    pub const REFUSED: u8 = 0x28;
    /// Un rayon vide choisi.
    pub const EMPTY: u8 = 0x45;
}

/// La répétition d'une flèche tenue : `PadKeyRepeat(touche, 8, 0x14)`.
pub const REPEAT: (u16, u16) = (8, 0x14);

/// Les tours d'attente d'un message (refus, achat) : la page change au tour où le compteur
/// **valait** 31 (`ItemShopRefusalWait`, `PartsShopRefusalWait`).
pub const MESSAGE_TOURS: u16 = 0x1F;

/// `ShopFadeStepA` / `B` avec une période de 1 : le niveau rapproché de `target` de `step` ; vrai
/// seulement s'il y était **déjà**.
pub fn fade(level: &mut i8, target: i8, step: i8) -> bool {
    crate::movie::brightness_step(level, 0, target, 1, step)
}

/// Le pas « doublé » des fondus : `(vitesse & 0x7F) << 1`, sur un octet.
pub fn double(frames: u8) -> i8 {
    ((frames & 0x7F) << 1) as i8
}
