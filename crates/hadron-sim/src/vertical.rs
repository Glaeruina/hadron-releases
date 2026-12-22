//! Le mouvement vertical d'un Robo : saut, poussée tant que A est tenu, gravité, atterrissage
//! sur un sol plat (EXP-017, relevés 4 et 5).
//!
//! Image : un ressort sous les pieds. Au moment où A est enfoncé, il donne un coup vers le
//! haut ; tant que A reste tenu, il redonne quelques petits coups ; la gravité, elle, tire
//! vers le bas à **chaque** pas, en l'air comme au sol.
//!
//! En vrai (valeurs du Ray Mk II avec les Standard Legs) : impulsion 3 597, gravité 1 202,
//! 4 poussées après la première au plus. Ordre dans un pas : impulsion, gravité, puis
//! `hauteur += vitesse` (`IntegrateMotion` avec le drapeau 2), puis contact avec le sol.
//!
//! Reprise à l'atterrissage (état 17) : au contact, une « intensité de chute » compare la
//! vitesse d'impact à celle d'une chute de référence ; au pas suivant, la reprise vaut
//! `arrondi(intensité × reprise maximale) + supplément` ; tant qu'elle dure, A est ignoré.
//!
//! Pas encore ici : l'airdash (il pose le supplément), les pentes et les obstacles (Phase 6).

use hadron_fx::Fx32;

use crate::{Buttons, Pad};

/// La gravité par pas, telle que `UpdateRobo` la calcule (`0x020F5060`–`0x020F50A4`) :
/// `(((base × 716) >> 8) × jambes) >> 8`, avec `base` = 430 dans nos relevés (origine
/// inconnue) et `jambes` le coefficient 8.8 des jambes (`0x100` = 1,0 pour les Standard Legs).
pub fn gravity(base: i32, legs_factor: u16) -> Fx32 {
    let scaled = base.wrapping_mul(716) >> 8;
    Fx32::from_raw(scaled.wrapping_mul(i32::from(legs_factor)) >> 8)
}

/// L'impulsion d'un saut (`0x020F59BC`–`0x020F5B1C`) : la vitesse de départ pour monter à la
/// hauteur `height`, `(n·g + √(n²·g² + 8·g·H)) / 2n`, avec les arrondis du jeu.
///
/// `n` = `S + 0x3A0C` (4 dans nos relevés), `height` = `S + 0x3A08` (14,0).
pub fn jump_impulse(gravity: Fx32, n: i32, height: Fx32) -> Fx32 {
    let g = i64::from(gravity.raw());
    let round = |p: i64| (p.wrapping_add(0x800) >> 12) as i32;
    // g², arrondi.
    let g2 = round(g * g);
    let a = n.wrapping_mul(g2);
    // 8g, calculé comme le jeu : (g << 15) arrondi >> 12.
    let g8 = round(g << 15);
    let b = round(i64::from(height.raw()) * i64::from(g8));
    let under_root = n.wrapping_mul(a).wrapping_add(b);
    let root = Fx32::from_raw(under_root).sqrt().raw();
    let t = gravity.raw().wrapping_mul(n).wrapping_add(root);
    // Moitié arrondie (<< 11 sur 64 bits, + 0x800, >> 12), puis division par n.
    let half = round(i64::from(t) << 11);
    Fx32::from_raw(half / n)
}

/// L'intensité d'une chute, au contact avec le sol (`0x020F9508`–`0x020F95B4`) :
/// `−vitesse d'impact / √(2g × hauteur de référence)`, bornée entre 1 et 1,0.
/// Hauteur de référence = `[arg + 0x44]` (16,0 dans nos relevés).
pub fn fall_intensity(impact_vy: Fx32, gravity: Fx32, reference_height: Fx32) -> Fx32 {
    let round = |p: i64| (p.wrapping_add(0x800) >> 12) as i32;
    // 2g, calculé comme le jeu : (g << 13) arrondi >> 12.
    let two_g = round(i64::from(gravity.raw()) << 13);
    let under_root = round(i64::from(two_g) * i64::from(reference_height.raw()));
    let root = Fx32::from_raw(under_root).sqrt();
    let intensity = (-impact_vy).div(root);
    intensity.clamp(Fx32::from_raw(1), Fx32::ONE)
}

/// Les réglages du saut pour un Robo et une arène.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpParams {
    pub impulse: Fx32,
    /// La hauteur visée (`S + 0x3A08`), d'où l'impulsion est tirée ; l'IA en déduit la
    /// vitesse verticale d'une poussée (hauteur / poussées, `AiProbeChargeDodges`).
    pub height: Fx32,
    pub gravity: Fx32,
    /// La gravité de base, sans le coefficient des jambes et du corps (`(base × 716) >> 8`,
    /// calculée au début d'`UpdateRobo`) : celle que pèsent le sursaut et le DOWN
    /// (`× hit_24`, `× hit_2e`) `[CRA][CONFIRMÉ EXP-062]` (`UG_01`, coefficient 1,5 : −1 202
    /// par pas pendant son sursaut, −1 803 en chute normale).
    pub base_gravity: Fx32,
    /// Poussées supplémentaires tant que A est tenu (4 dans nos relevés).
    pub extra_pushes: u8,
    /// Hauteur du sol (plat pour l'instant ; 0,1 = 410 dans l'arène de test).
    pub floor: Fx32,
    /// Hauteur de chute de référence pour l'intensité (`[arg + 0x44]`, 16,0).
    pub reference_fall: Fx32,
    /// Reprise maximale d'une chute, en pas (`S + 0x3A14`, 8).
    pub max_landing_lag: i16,
}

/// L'état vertical d'un Robo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vertical {
    pub y: Fx32,
    pub vy: Fx32,
    pub airborne: bool,
    /// Poussées encore possibles si A reste tenu.
    pub pushes_left: u8,
    /// Intensité de la chute qui vient de finir (`S + 0x38`), à transformer en reprise au
    /// pas suivant.
    pub landed: Option<Fx32>,
    /// Pas de reprise restants (`S + 0x24`).
    pub landing_lag: i16,
    /// Durée totale de la reprise en cours (`S + 0x22`), posée avec elle : l'animation de
    /// l'atterrissage en tire son avancement (EXP-019, relevé 14).
    pub landing_total: i16,
    /// Vrai pendant la reprise (état 17) : A est ignoré.
    pub recovering: bool,
    /// Supplément de reprise (`S + 0x26`), posé par l'airdash (pas encore écrit).
    pub lag_bonus: i16,
}

impl Vertical {
    /// Debout sur le sol.
    pub fn on_floor(params: &JumpParams) -> Self {
        Self {
            y: params.floor,
            vy: Fx32::ZERO,
            airborne: false,
            pushes_left: 0,
            landed: None,
            landing_lag: 0,
            landing_total: 0,
            recovering: false,
            lag_bonus: 0,
        }
    }

    /// Un pas, avec la lecture de la manette faite à la fin du tour précédent (EXP-016).
    ///
    /// Rend `true` si la reprise à l'atterrissage a bloqué ce pas (il restait des pas de
    /// reprise, `S + 0x24 > 0`) : le jeu saute alors aussi le virage et la vitesse au sol
    /// (`0x020F52F0`, relevé 16).
    pub fn step(&mut self, pad: Pad, params: &JumpParams) -> bool {
        let blocked = self.advance(pad, params);
        if self.airborne && self.y < params.floor {
            self.land(params);
        }
        blocked
    }

    /// Comme [`Vertical::step`], mais **sans** décider de l'atterrissage : dans une vraie
    /// arène, c'est le suivi du sol qui en décide (`crate::ground`), après le glissement.
    pub fn advance(&mut self, pad: Pad, params: &JumpParams) -> bool {
        // Le pas qui suit un contact : la reprise (`0x020F5280`–`0x020F52CC`). On ne garde la
        // nouvelle valeur que si elle dépasse celle en cours. **Au sol seulement** : le
        // gestionnaire du sous-état 0 part vers la branche « en l'air » quand `S + 1` = 2
        // (`0x020F521C`), et seule la branche au sol convertit l'atterrissage en attente
        // (`0x020F5234`) ; en l'air, `S + 0x38` attend `[CRA][CONFIRMÉ EXP-037]` (`SP_12`, qui
        // rebondit un pas sur deux : un atterrissage posé pendant la visée de la bombe
        // survivait jusqu'à un pas « en l'air » et y devenait une reprise que le jeu n'a pas).
        if !self.airborne
            && let Some(intensity) = self.landed.take()
        {
            let scaled = (i64::from(intensity.raw()) * i64::from(params.max_landing_lag))
                .wrapping_add(0x800)
                >> 12;
            let lag = (scaled as i16).wrapping_add(self.lag_bonus);
            if lag > self.landing_lag {
                // Le jeu range d'abord le total (`S + 0x22`), puis le restant (`S + 0x24`).
                self.landing_total = lag;
                self.landing_lag = lag;
            }
            self.lag_bonus = 0;
            self.recovering = true;
        }
        // Pendant la reprise : tant qu'il reste des pas, on décompte et A est ignoré. Le pas
        // qui trouve 0 sort de la reprise **et** accepte un saut (relevé 9 : A vu avec 1 pas
        // restant → saut au pas suivant).
        let mut blocked = false;
        if self.recovering {
            if self.landing_lag > 0 {
                self.landing_lag -= 1;
                blocked = true;
            } else {
                self.recovering = false;
            }
        }

        if !self.airborne {
            if !blocked && pad.pressed.contains(Buttons::A) {
                // Le saut : première impulsion.
                self.vy = params.impulse;
                self.pushes_left = params.extra_pushes;
                self.airborne = true;
            }
        } else if self.pushes_left > 0 {
            if pad.held.contains(Buttons::A) {
                self.vy += params.impulse;
                self.pushes_left -= 1;
            } else {
                // A lâché : plus de poussée pour ce saut.
                self.pushes_left = 0;
            }
        }

        // La gravité, à chaque pas.
        self.vy -= params.gravity;

        if self.airborne {
            self.y += self.vy;
        } else {
            // Au sol, la vitesse verticale repart de 0 à chaque pas. (La gravité de ce pas entre
            // quand même dans l'élan passé à `IntegrateMotion`, qui la couche sur le sol : c'est
            // `Mover` qui l'ajoute, relevé 15 d'EXP-036.)
            self.vy = Fx32::ZERO;
        }
        blocked
    }

    /// Contact avec le sol : intensité de la chute (d'après la vitesse verticale du moment),
    /// puis ramené au sol, vitesse annulée. Aussi appelé à la fin d'un airdash qui finit au
    /// ras du sol (relevé 17).
    pub fn land(&mut self, params: &JumpParams) {
        let intensity = fall_intensity(self.vy, params.gravity, params.reference_fall);
        self.touch_down(params.floor, intensity);
    }

    /// Posé à la hauteur `y`, avec l'intensité de la chute déjà calculée (par le suivi du
    /// sol, dans une vraie arène).
    pub fn touch_down(&mut self, y: Fx32, intensity: Fx32) {
        self.landed = Some(intensity);
        self.y = y;
        self.vy = Fx32::ZERO;
        self.airborne = false;
        self.pushes_left = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ray_mk2() -> JumpParams {
        let gravity = gravity(430, 0x100);
        JumpParams {
            impulse: jump_impulse(gravity, 4, Fx32::from_raw(0xE000)),
            height: Fx32::from_raw(0xE000),
            gravity,
            base_gravity: gravity,
            extra_pushes: 4,
            floor: Fx32::from_raw(410),
            reference_fall: Fx32::from_int(16),
            max_landing_lag: 8,
        }
    }

    #[test]
    fn formulas_give_the_measured_numbers() {
        let p = ray_mk2();
        assert_eq!(p.gravity.raw(), 1202);
        assert_eq!(p.impulse.raw(), 3597);
    }

    #[test]
    fn fall_intensity_of_a_small_hop() {
        // Relevé 8 : impact à −2 413 → 787, soit une reprise de arrondi(787 × 8) = 2 pas.
        let p = ray_mk2();
        let i = fall_intensity(Fx32::from_raw(-2413), p.gravity, p.reference_fall);
        assert_eq!(i.raw(), 787);
        // Une grande chute est bornée à 1,0.
        let big = fall_intensity(Fx32::from_raw(-18030), p.gravity, p.reference_fall);
        assert_eq!(big, Fx32::ONE);
    }

    #[test]
    fn a_tap_gives_a_small_hop() {
        // Relevé 4 : A vu une fois → vy 2 395, 1 193, −9, −1 211, puis au sol.
        let p = ray_mk2();
        let mut v = Vertical::on_floor(&p);
        let tap = Pad::default().read(Buttons::A);
        let release = tap.read(Buttons::NONE);
        v.step(tap, &p);
        let mut seen = vec![(v.y.raw(), v.vy.raw())];
        for _ in 0..4 {
            v.step(release, &p);
            seen.push((v.y.raw(), v.vy.raw()));
        }
        assert_eq!(
            seen,
            vec![
                (2805, 2395),
                (3998, 1193),
                (3989, -9),
                (2778, -1211),
                (410, 0)
            ]
        );
        assert!(!v.airborne);
    }

    #[test]
    fn holding_a_pushes_five_times_at_most() {
        let p = ray_mk2();
        let mut v = Vertical::on_floor(&p);
        let mut pad = Pad::default().read(Buttons::A);
        let mut vys = Vec::new();
        for _ in 0..7 {
            v.step(pad, &p);
            vys.push(v.vy.raw());
            pad = pad.read(Buttons::A); // toujours tenu
        }
        assert_eq!(vys, vec![2395, 4790, 7185, 9580, 11975, 10773, 9571]);
    }
}
