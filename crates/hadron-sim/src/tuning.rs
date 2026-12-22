//! Les réglages de déplacement d'un Robo, calculés à partir de ses pièces (EXP-017,
//! relevé 19). Référence : docs/re/systems/movement.md.
//!
//! Image : trois crans et un curseur. Pour chaque réglage, la fiche du **corps** donne trois
//! valeurs, petite, normale, grande ; les **jambes** donnent un curseur de 0 à 2 (1 =
//! « normale »). Entre 0 et 1, on glisse de « petite » à « normale » ; entre 1 et 2, de
//! « normale » à « grande ». Le jeu fait ce calcul une fois, à la création du Robo, et range
//! les résultats dans un bloc de sa structure (`S + 0x39F8..0x3A2C`).
//!
//! Ce module ne connaît pas les fichiers : il reçoit des nombres. La lecture des fiches
//! (`hadron-formats`) et le choix de chaque trio vivent dans `hadron-assets`.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::direction::TurnParams;
use crate::motion::MotionParams;
use crate::vertical::{JumpParams, gravity, jump_impulse};
use crate::walk::{AirParams, AirdashParams, MoverParams, WalkParams};

/// Le type d'un corps : `s16 [body + 0x1AC]` de sa fiche `[CRA]` (code lu, EXP-025). Il
/// change plusieurs comportements du combat ; on ne sait pas encore ce que chaque type
/// « veut dire », d'où un simple numéro plutôt que des noms inventés.
///
/// Image : une étiquette de couleur sur le mannequin. Le jeu la regarde à certains moments
/// (départ de l'airdash, atterrissage) pour choisir quoi faire.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct BodyType(pub i16);

impl BodyType {
    /// Les airdashes rendus (à l'atterrissage, à la création, à la fin d'une reprise) :
    /// `S + 0x3A2A` pour le type 1, `S + 0x3A28` sinon (`0x020F59D0`, `0x020F5C04`,
    /// `0x020F9574`) `[CRA]` (code lu ; EXP-025, relevé 3 : `LS_01` part avec 3).
    pub fn airdash_count(self, tuning: &RoboTuning) -> i16 {
        if self.0 == 1 {
            tuning.extra_count
        } else {
            tuning.airdash_count
        }
    }

    /// Le sous-état `S + 4` choisi au départ d'un airdash (`0x020F5DE0`) `[CRA]` (code lu) :
    /// 5 pour le type 1, 7 pour les types 2 et 3, 6 sinon (l'airdash de `SP_07`,
    /// `0x020F6D3C`). Les gestionnaires 5 (`0x020F6C28`) et 7 (`0x020F6EC4`) ne sont pas
    /// encore reproduits `[INCONNU]`.
    pub fn airdash_substate(self) -> i8 {
        match self.0 {
            1 => 5,
            2 | 3 => 7,
            _ => 6,
        }
    }
}

/// Ce que la fiche du **corps** change au mouvement, hors du bloc de réglages (EXP-025) :
/// lu par le jeu dans la fiche elle-même (`[S + 0x370]`), à chaque pas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BodyTraits {
    /// `body + 0x1AC`.
    pub body_type: BodyType,
    /// `s16 body + 0x1C0` : inclinaison de l'élan de l'airdash (crans d'angle).
    pub airdash_tilt: i16,
    /// `s16 body + 0x1BE` ≠ 0 : dessin figé pendant l'élan de l'airdash (EXP-025).
    pub frozen_rush: bool,
    /// `fx32 body + 0x234` : rayon de la bulle de collision.
    pub bubble_radius: i32,
}

/// Place le curseur `cursor` (8.8, `0x100` = 1,0) sur le trio `[petit, normal, grand]`
/// (`0x020FA190`, notre nom `TrioLerp`). `[CRA][CONFIRMÉ EXP-017]`
///
/// Les calculs se font sur 32 bits, comme sur la console : l'écart est multiplié par le
/// curseur, puis décalé de 8 bits **avec son signe** (`asr`), donc arrondi vers le bas.
pub fn trio_lerp([low, normal, high]: [i32; 3], cursor: u16) -> i32 {
    let t = i32::from(cursor);
    if t <= 0x100 {
        low.wrapping_add(normal.wrapping_sub(low).wrapping_mul(t) >> 8)
    } else {
        normal.wrapping_add(high.wrapping_sub(normal).wrapping_mul(t - 0x100) >> 8)
    }
}

/// Le bloc de réglages calculé par `0x020F9FE4` (notre nom `ComputeMoveTuning`) et rangé à
/// partir de `S + 0x39F8`, avec la taille et le signe que le jeu utilise pour chaque champ.
/// `[CRA][CONFIRMÉ EXP-017]` (relevé 19, au bit près pour deux paires de jambes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RoboTuning {
    /// `S + 0x39F8` : vitesse maximale au sol.
    pub ground_max_speed: Fx32,
    /// `S + 0x3A00` : accélération au sol.
    pub ground_accel: Fx32,
    /// `s16 S + 0x3A04` : rotation maximale de la direction de marche par pas.
    pub max_turn: i16,
    /// `s16 S + 0x3A06` : recopié du corps (`+0x1F2`) ; rôle `[INCONNU]`.
    pub value_3a06: i16,
    /// `S + 0x3A08` : hauteur de saut visée.
    pub jump_height: Fx32,
    /// `s16 S + 0x3A0C` : `n`, poussées après la première tant que A est tenu.
    pub jump_pushes: i16,
    /// `u16 S + 0x3A0E` : vitesse horizontale maximale en l'air.
    pub air_max_speed: u16,
    /// `S + 0x3A10` : poussée de la croix en l'air.
    pub air_accel: Fx32,
    /// `s16 S + 0x3A14` : reprise maximale d'une chute, en pas.
    pub max_landing_lag: i16,
    /// `u16 S + 0x3A16` : coefficient de gravité (8.8).
    pub gravity_factor: u16,
    /// `s16 S + 0x3A18` : pas de préparation de l'airdash.
    pub airdash_prep: i16,
    /// `s16 S + 0x3A1A` : supplément de reprise à la fin de l'élan.
    pub airdash_lag_bonus: i16,
    /// `S + 0x3A1C` : rôle `[INCONNU]` (16,0 pour le Ray Mk II).
    pub value_3a1c: Fx32,
    /// `u16 S + 0x3A20` : pas d'élan de l'airdash.
    pub airdash_steps: u16,
    /// `S + 0x3A24` : vitesse de l'élan, par pas.
    pub airdash_speed: Fx32,
    /// `s16 S + 0x3A28` : airdashes par saut (corps + jambes, sans curseur).
    pub airdash_count: i16,
    /// `s16 S + 0x3A2A` : airdashes (doubles sauts) rendus à l'atterrissage à un corps de
    /// type 1, corps + jambes (EXP-025 ; `LS_01` + `LG_PLUSONE` : 4 au lieu de 3,
    /// [CRA][CONFIRMÉ EXP-027], relevé 3). Jamais lu pour un corps d'un autre type (sonde
    /// `extra_probe.lua`, `SP_07`).
    pub extra_count: i16,
}

/// Les réglages communs à tous les Robos, lus dans `perform/common/cmn001.bin` (le jeu passe
/// l'adresse de cette fiche à `UpdateRobo`). `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CommonTuning {
    /// `u16 +0x08` : seuil du virage serré (`0x8000`).
    pub sharp_threshold: u16,
    /// `+0x40` : base de la gravité (430).
    pub gravity_base: i32,
    /// `+0x44` : hauteur de chute de référence (16,0).
    pub reference_fall: Fx32,
    /// `+0x48` : vitesse de descente d'un tir en l'air (0,75 par pas).
    pub shot_descent: Fx32,
    /// `+0x04` : durée du geste du pod (3 pas, EXP-030).
    pub pod_gesture: i16,
    /// `+0x34` : durée du geste d'un pod de type 2 (`PO_HADRON`, 15 pas, EXP-037).
    pub hadron_pod_gesture: i16,
    /// `+0x32` : durée de la pause après la salve d'une bombe de type 2 (`BM_HADRON`, 38
    /// pas, EXP-037).
    pub hadron_bomb_pause: i16,
}

/// Les réglages d'`IntegrateMotion` et le coefficient de l'envie sur un sol plat : le jeu
/// les réécrit à chaque pas (`0x020F9634`–`0x020F9644`), et ils valent 1,0, 1,0, 0, 0 et
/// 1,0 dans tous nos relevés (4 traces, 1 838 pas). Ils viennent de la surface : la glace les
/// change (`walk::ice_motion`), le sol plat les laisse à ces valeurs `[CRA][CONFIRMÉ EXP-036]`
/// (docs/re/systems/movement.md, `S + 0x3C`, `+0x40`, `+0x64`).
pub const FLAT_GROUND_MOTION: MotionParams = MotionParams {
    limit: Fx32::ONE,
    blend: Fx32::ONE,
    slope_gravity: Fx32::ZERO,
    push: Vec3::ZERO,
};

/// Coefficient de l'envie (`S + 0x44`) sur un sol plat, voir [`FLAT_GROUND_MOTION`].
pub const FLAT_GROUND_COEFFICIENT: Fx32 = Fx32::ONE;

impl RoboTuning {
    /// Tous les réglages de la marche, du saut et de l'airdash, pour un sol plat de hauteur
    /// `floor` (0,1 = 410 dans l'arène de test), avec ce que la fiche du corps y change.
    ///
    /// Pas encore ici : les multiplicateurs avec lesquels `0x020F9F58` recalcule à chaque pas
    /// la vitesse maximale, `value_3a1c` et la vitesse de l'élan (1,0 dans nos relevés,
    /// origine `[INCONNU]`).
    pub fn mover_params(
        &self,
        common: &CommonTuning,
        floor: Fx32,
        body: BodyTraits,
    ) -> MoverParams {
        let body_type = body.body_type;
        let g = gravity(common.gravity_base, self.gravity_factor);
        let n = i32::from(self.jump_pushes);
        MoverParams {
            walk: WalkParams {
                turn: TurnParams {
                    sharp_threshold: common.sharp_threshold,
                    max_turn: self.max_turn,
                    // Le virage serré pèse la direction voulue par l'accélération au sol.
                    sharp_blend: self.ground_accel,
                },
                max_speed: self.ground_max_speed,
                accel: self.ground_accel,
                coefficient: FLAT_GROUND_COEFFICIENT,
                motion: FLAT_GROUND_MOTION,
            },
            air: AirParams {
                accel: self.air_accel,
                max_speed: Fx32::from_raw(i32::from(self.air_max_speed)),
            },
            jump: JumpParams {
                impulse: jump_impulse(g, n, self.jump_height),
                height: self.jump_height,
                gravity: g,
                base_gravity: gravity(common.gravity_base, 0x100),
                // Les poussées supplémentaires sont ce même `n` (relevé 19 : 4 avec les
                // Standard Legs, 3 avec les jambes CARAT).
                extra_pushes: self.jump_pushes as u8,
                floor,
                reference_fall: common.reference_fall,
                max_landing_lag: self.max_landing_lag,
            },
            airdash: AirdashParams {
                prep_steps: self.airdash_prep,
                dash_steps: self.airdash_steps,
                dash_speed: self.airdash_speed,
                lag_bonus: self.airdash_lag_bonus,
                // Le jeu recopie ce `s16` dans un `s8` (`S + 3`) à chaque atterrissage.
                count: body_type.airdash_count(self) as i8,
                body_type,
                double_jump_height: self.value_3a1c,
                // `−angle`, sur 16 bits (`rsb`, `lsl`, `lsr`).
                tilt: Angle::from_raw((i32::from(body.airdash_tilt).wrapping_neg()) as u16),
                frozen_rush: body.frozen_rush,
                transform_turn: self.value_3a06,
            },
            shot_descent: common.shot_descent,
            pod_gesture: common.pod_gesture,
            hadron_pod_gesture: common.hadron_pod_gesture,
            hadron_bomb_pause: common.hadron_bomb_pause,
            bubble_radius: Fx32::from_raw(body.bubble_radius),
            // La glace d'une arène quelconque (fiche + 0x170 = 1,0 ; + 0x174 = 0) ; celle de
            // `stage013` est posée par l'appelant, qui connaît l'arène.
            ice: crate::walk::ice_motion(Fx32::ONE, Fx32::ZERO),
            belt_speed: Fx32::ZERO,
            soil: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le trio de la vitesse maximale au sol du Ray Mk II (`body/SP_07.bin`, `+0x1D4`).
    const RAY_SPEED: [i32; 3] = [5014, 8356, 11674];

    #[test]
    fn cursor_one_gives_the_normal_value() {
        assert_eq!(trio_lerp(RAY_SPEED, 0x100), 8356);
    }

    #[test]
    fn cursor_ends_give_low_and_high() {
        assert_eq!(trio_lerp(RAY_SPEED, 0), 5014);
        assert_eq!(trio_lerp(RAY_SPEED, 0x200), 11674);
    }

    #[test]
    fn both_halves_match_the_game() {
        // Relevé 19, jambes CARAT : curseur 0x133 (au-dessus de 1).
        assert_eq!(trio_lerp(RAY_SPEED, 0x133), 9017);
        // Standard Legs : vitesse en l'air, curseur 0x3 (presque « petit »).
        assert_eq!(trio_lerp([11264, 15770, 20275], 0x3), 11316);
        // CARAT : nombre de poussées, curseur 0xE6 : 3 + (1 × 230) >> 8 = 3.
        assert_eq!(trio_lerp([3, 4, 8], 0xE6), 3);
    }

    #[test]
    fn shift_rounds_down_even_for_a_falling_trio() {
        // Un trio qui descend : l'écart est négatif, le décalage avec signe arrondit vers
        // le bas (−3 × 0x80 = −384 ; −384 >> 8 = −2, pas −1).
        assert_eq!(trio_lerp([10, 7, 0], 0x80), 8);
        // Au-dessus de 1 : −3 × 0x55 = −255 ; −255 >> 8 = −1 → 6.
        assert_eq!(trio_lerp([10, 7, 4], 0x155), 6);
    }
}
