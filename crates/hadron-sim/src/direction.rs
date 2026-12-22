//! De la croix à la direction de marche (EXP-017, relevés 10 et 13). Référence :
//! docs/re/systems/movement.md.
//!
//! Image : la croix ne dit pas « nord, sud, est, ouest » ; elle dit « devant, derrière,
//! gauche, droite » **pour la caméra**. Le jeu transforme d'abord la croix en un angle
//! (`direction voulue`). Ensuite, le Robo ne pivote pas d'un coup : comme une voiture, sa
//! direction de marche tourne vers la direction voulue d'un angle limité à chaque pas.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::Buttons;

/// L'angle de chaque position de la croix, à ajouter à l'angle de la caméra (table de 16
/// `u16` à `0x0210A454`, ov2). Case = bits droite (1), gauche (2), haut (4), bas (8).
/// `[CRA][CONFIRMÉ EXP-017]`
///
/// Les directions opposées s'annulent (droite + gauche + haut = haut). Quand il ne reste
/// rien (droite + gauche, haut + bas…), la case vaut `0xFFFF` : le jeu calcule **quand même**
/// une direction avec cet angle. Impossible sur la croix d'une DS, et BizHawk ne laisse pas
/// passer ces appuis : lu, jamais observé.
pub const PAD_ANGLES: [u16; 16] = [
    0xFFFF, 0x4000, 0xC000, 0xFFFF, // rien, droite, gauche, droite + gauche
    0x8000, 0x6000, 0xA000, 0x8000, // haut, haut-droite, haut-gauche, haut + les deux
    0x0000, 0x2000, 0xE000, 0x0000, // bas, bas-droite, bas-gauche, bas + les deux
    0xFFFF, 0x4000, 0xC000, 0xFFFF, // haut + bas, … + droite, … + gauche, tout
];

/// Le numéro de croix : les 4 bits des directions, ramenés de 0 à 15.
pub const fn pad_number(held: Buttons) -> usize {
    ((held.bits() & 0xF0) >> 4) as usize
}

/// La direction voulue (`WishDirectionFromPad`, `0x020F4F8C`) : `None` si aucune direction
/// n'est tenue (le jeu ne touche alors pas à l'ancienne valeur). `[CRA][CONFIRMÉ EXP-017]`
///
/// Le jeu tourne (0, 0, 1,0) par une matrice de rotation Y, ce qui donne exactement
/// `(sin, 0, cos)` de l'angle, puis normalise ce vecteur.
pub fn wish_direction(held: Buttons, camera_angle: Angle) -> Option<Vec3> {
    let number = pad_number(held);
    if number == 0 {
        return None;
    }
    let angle = Angle::from_raw(PAD_ANGLES[number]) + camera_angle;
    Some(Vec3::new(angle.sin(), Fx32::ZERO, angle.cos()).normalize_or_up())
}

/// Les réglages du virage. `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TurnParams {
    /// Au-delà de cet écart d'angle, virage spécial (`u16 [réglages + 8]` ; relevé :
    /// `0x8000`, un demi-tour, donc jamais dépassé).
    pub sharp_threshold: u16,
    /// Angle de virage maximal par pas (`s16 S + 0x3A04` ; relevé : 4 110 ≈ 22,6°).
    pub max_turn: i16,
    /// Poids de la direction voulue dans le virage spécial (`S + 0x3A00` ; relevé : 438 et
    /// 430 = l'accélération au sol de chaque Robo).
    pub sharp_blend: Fx32,
}

/// Fait tourner la direction de marche vers la direction voulue (début du virage de
/// `UpdateRobo`, `0x020F52FC`–`0x020F5464`). Rend `false` seulement après un virage spécial
/// (le drapeau du jeu ; il décide de la suite du calcul de la vitesse). `[CRA][CONFIRMÉ EXP-017]`
pub fn turn(direction: &mut Vec3, speed: &mut Fx32, wish: Vec3, params: &TurnParams) -> bool {
    // 1. Les deux directions vues de dessus (hauteur oubliée), ramenées à une longueur de 1.
    let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
    if !flat(wish).is_nonzero() {
        return true;
    }
    let wish = flat(wish).normalize_or_up();
    let current = flat(*direction).normalize_or_up();

    // 2. L'écart d'angle, sur 16 bits : `gap` = sa taille, `delta` dit dans quel sens.
    let delta = Angle::atan2(wish.x, wish.z) - Angle::atan2(current.x, current.z);
    let gap = (delta.raw() as i16).wrapping_abs() as u16; // −0x8000 donne 0x8000

    if gap > params.sharp_threshold {
        // 3a. Virage spécial (lu, jamais observé) : mélange des deux mouvements ; la vitesse
        //     devient la longueur du mélange.
        let mixed = wish.scale(params.sharp_blend) + direction.scale(*speed);
        *speed = mixed.length();
        *direction = mixed.normalize_or_up();
        return false;
    }
    if speed.raw() <= 0x400 {
        // 3b. Presque à l'arrêt (vitesse ≤ 0,25) : on s'aligne d'un coup.
        *direction = wish.normalize_or_up();
    } else {
        // 3c. Sinon : on tourne d'au plus `max_turn`, du côté le plus court.
        let step = i32::from(gap).min(i32::from(params.max_turn));
        let step = if delta.raw() > 0x8000 { -step } else { step };
        *direction = direction
            .rotate_y(Angle::from_raw(step as u16))
            .normalize_or_up();
    }
    true
}

/// La vitesse au sol s'approche de la vitesse visée d'au plus `accel` par pas, en montant
/// comme en descendant (fin du virage d'`UpdateRobo`, `0x020F5464`–`0x020F54F0`), seulement si
/// [`turn`] a rendu `true`. `[CRA][CONFIRMÉ EXP-017]`
///
/// Image : une pédale d'accélérateur. La croix tenue appuie à fond (vitesse visée = vitesse
/// maximale), la croix lâchée relâche tout (vitesse visée = 0) ; la vitesse suit la pédale,
/// mais d'un cran à la fois.
///
/// En vrai : vitesse visée = `longueur(voulue) × vitesse maximale` (produit arrondi) ; la
/// direction voulue est remise à zéro avant chaque lecture de la croix, donc sa longueur vaut
/// ≈ 1,0 (croix tenue) ou 0. Relevé : `S + 0x39F8` = 8 356 / 8 192, `S + 0x3A00` = 438 / 430.
pub fn ground_speed(speed: Fx32, wish: Vec3, max_speed: Fx32, accel: Fx32) -> Fx32 {
    let target = wish.length().mul_round(max_speed);
    if target > speed {
        if target - speed > accel {
            speed + accel
        } else {
            target
        }
    } else if speed - target > accel {
        speed - accel
    } else {
        target
    }
}
