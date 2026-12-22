//! Les menaces des bombes et des pods (Phase 10, sous-étape 10.4, palier 4d2) : le cerveau
//! se demande si, en restant où il est, une bombe ou un pod (le sien ou celui de l'autre)
//! le toucherait bientôt.
//!
//! Image : le Robo se voit comme une galette posée au sol (les hauteurs sont oubliées). Chaque
//! obus en vol, chaque mine, chaque boule d'explosion est une autre galette qui glisse sur sa
//! lancée jusqu'à la fin de sa vie : se rencontrent-elles, et quand ? Si la rencontre la plus
//! proche vient en moins de deux poussées de saut, c'est une menace.
//!
//! En vrai : `AiScanPodThreatsHere` (`0x02106B98`, avec `AiSweepPodThreats`) puis
//! `AiScanBombThreatsHere` (`0x02102A0C`, avec `AiBombThreatTest`), dans le cas 3
//! d'`AiBrainThinkStep`, après les premières décisions `[CRA][code lu]`. Un examen n'a lieu que
//! si son délai est écoulé ; une décision (`AiJumpButtonStep`, palier 5) le repose.

use hadron_fx::{Fx32, Vec3};

use crate::bomb::{Blast, BlastParams, Bomb, BombParams, ShellState};
use crate::collision::spheres_meet;
use crate::pod::{Pod, PodParams, PodState};

/// Les bombes regardent un pas devant (1,0) ; les pods, sans limite.
const BOMB_HORIZON: i32 = 0x1000;
const POD_HORIZON: i32 = i32::MAX;

/// `AiBrain + 0x5F8` à `+0x610` : les deux examens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Threats {
    /// `+0x5F8`, `+0x608` : pas avant le prochain examen.
    pub bomb_cooldown: i32,
    pub pod_cooldown: i32,
    /// `+0x5FC`, `+0x60C` : une menace (la plus proche rencontre sous 2 poussées de saut).
    pub bomb: bool,
    pub pod: bool,
    /// `+0x600`, `+0x610` : la plus proche rencontre, en pas (`0x7FFFF` : aucune ; laissée à
    /// `0x7FFFFFFF` quand l'examen attend).
    pub bomb_min: i32,
    pub pod_min: i32,
}

/// Le Robo qui pense, tel que les examens le lisent.
#[derive(Clone, Copy, Debug)]
pub struct Here {
    /// Le centre de son corps (`S + 0x308`), mis à plat.
    pub center: Vec3,
    /// Le rayon de son cercle de poussée (`body + 0x238`).
    pub radius: Fx32,
    /// Ses poussées de saut après la première (`s16 S + 0x3A0C`).
    pub jump_pushes: i32,
}

/// Les armes d'un Robo ; `mine` : ce sont celles du Robo qui pense (le propriétaire,
/// `bombe + 0x06` ou `pod + 0x06`, est son numéro `S + 0x1A`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Arms<'a> {
    pub mine: bool,
    pub bomb: Option<(&'a Bomb, &'a BombParams)>,
    pub pod: Option<(&'a Pod, &'a PodParams)>,
}

/// Le Robo tel que le voient les balayages : une galette à plat (centre, rayon) qui glisse de
/// `velocity` par pas (à plat aussi), pendant au plus `horizon` pas (fx32) ; immobile et sans
/// limite pour les examens des menaces, en marche vers son repère pour la navigation.
#[derive(Clone, Copy, Debug)]
pub struct Glider {
    pub at: Vec3,
    pub velocity: Vec3,
    pub radius: Fx32,
    /// La limite (examens : sans limite pour les pods, un pas pour les bombes ; navigation : la
    /// durée du trajet, pour les deux).
    pub horizon: i32,
}

impl Glider {
    /// Le Robo `here`, mis à plat, qui glisse de `velocity` pendant au plus `horizon` pas.
    pub fn new(here: Here, velocity: Vec3, horizon: i32) -> Self {
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        Self {
            at: flat(here.center),
            velocity: flat(velocity),
            radius: here.radius,
            horizon,
        }
    }

    /// `AiSweepPodThreats` (`0x02106CB4`) sur le pod d'un Robo : la plus proche rencontre (fx32
    /// de pas), `None` sans rencontre.
    pub fn meets_pod(self, arms: Arms) -> Option<i32> {
        let (pod, params) = arms.pod?;
        pod_meets(pod, params, arms.mine, self)
    }

    /// `AiBombThreatTest` (`0x02102B2C`) sur la bombe d'un Robo.
    pub fn meets_bomb(self, arms: Arms) -> Option<i32> {
        let (bomb, params) = arms.bomb?;
        bomb_meets(bomb, params, arms.mine, self)
    }
}

impl Threats {
    /// Les deux examens, les pods puis les bombes, de nos armes et de celles de l'autre : le
    /// Robo immobile, sans limite pour les pods, un pas pour les bombes.
    pub fn scan(&mut self, here: Here, arms: [Arms; 2]) {
        let glider = Glider::new(here, Vec3::ZERO, POD_HORIZON);
        let pods = arms.map(|a| Some(glider.meets_pod(a)));
        (self.pod, self.pod_min) = examine(&mut self.pod_cooldown, pods, here.jump_pushes);
        let glider = Glider {
            horizon: BOMB_HORIZON,
            ..glider
        };
        let bombs = arms.map(|a| Some(glider.meets_bomb(a)));
        (self.bomb, self.bomb_min) = examine(&mut self.bomb_cooldown, bombs, here.jump_pushes);
    }
}

/// Un examen : rien tant que le délai court (il est décompté) ; sinon la plus proche des
/// rencontres, en pas (`>> 12`), et la menace si elle vient sous 2 poussées de saut.
fn examine(cooldown: &mut i32, meets: [Option<Option<i32>>; 2], pushes: i32) -> (bool, i32) {
    if *cooldown >= 1 {
        *cooldown -= 1;
        return (false, i32::MAX);
    }
    let min = meets
        .into_iter()
        .flatten()
        .flatten()
        .fold(i32::MAX, i32::min)
        >> 12;
    (min < pushes.wrapping_mul(2), min)
}

/// Une galette qui glisse : partie de `at` (mise à plat), elle avance de `velocity` par pas
/// pendant `left` (fx32 de pas, borné par l'horizon du Robo). La rencontre avec le Robo, qui
/// glisse aussi pendant ce temps : son instant × la durée, arrondi.
fn meets(me: Glider, at: Vec3, velocity: Vec3, size: Fx32, left: i32) -> Option<i32> {
    let span = Fx32::from_raw(left.min(me.horizon));
    let at = Vec3::new(at.x, Fx32::ZERO, at.z);
    let mut slide = velocity.scale(span);
    slide.y = Fx32::ZERO;
    let t = spheres_meet(me.at, me.velocity.scale(span), me.radius, at, slide, size)?;
    Some(span.mul_round(t).raw())
}

/// Les boules d'une explosion qui ne nous ont pas encore touchés (bit 2 si l'explosion est la
/// nôtre, bit 1 sinon) : leur vie restante = croissance + tenue (× la taille, 8.8) − leur âge ;
/// leur rayon × la taille.
fn blast_meets(
    blast: &Blast,
    params: &BlastParams,
    size: u16,
    ours: bool,
    me: Glider,
) -> Option<i32> {
    if !blast.active {
        return None;
    }
    let scaled = |v: u16| ((u32::from(v) * u32::from(size)) >> 8) as i32;
    let mask = if ours { 2 } else { 1 };
    blast
        .balls
        .iter()
        .filter(|b| b.active && b.touched & mask == 0)
        .filter_map(|b| {
            let left =
                (scaled(params.grow) + scaled(params.hold) - i32::from(b.age)).wrapping_shl(12);
            let radius = Fx32::from_raw(b.radius.raw().wrapping_mul(i32::from(size)) >> 8);
            meets(me, b.center, blast.velocity, radius, left)
        })
        .min()
}

/// `AiBombThreatTest` : les obus en vol (sauf les nôtres), les mines, et les explosions.
fn bomb_meets(bomb: &Bomb, params: &BombParams, ours: bool, me: Glider) -> Option<i32> {
    bomb.shells
        .iter()
        .filter_map(|shell| {
            let block = if shell.air {
                &params.air
            } else {
                &params.ground
            };
            let radius = block.blast.grown_radius.max(block.blast.final_radius);
            let left = shell.steps.raw().wrapping_sub(i32::from(shell.step) << 12);
            match shell.state {
                ShellState::Flying if ours => None,
                ShellState::Flying | ShellState::Laid => {
                    meets(me, shell.position, shell.direction, radius, left)
                }
                ShellState::Blasting => {
                    blast_meets(&shell.blast, &block.blast, shell.size, ours, me)
                }
                ShellState::Free => None,
            }
        })
        .min()
}

/// `AiSweepPodThreats` : les pods en vol (sauf les nôtres), et les explosions.
fn pod_meets(pod: &Pod, params: &PodParams, ours: bool, me: Glider) -> Option<i32> {
    let radius = params.blast.grown_radius.max(params.blast.final_radius);
    pod.slots
        .iter()
        .filter_map(|slot| match slot.state {
            PodState::Flying if ours => None,
            PodState::Flying => {
                let left = i32::from(slot.life).wrapping_shl(12);
                meets(me, slot.position, slot.velocity, radius, left)
            }
            PodState::Blasting => blast_meets(&slot.blast, &params.blast, slot.size, ours, me),
            PodState::Free => None,
        })
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une boule d'explosion de pod à 10,0 de nous (rayon 4,0, le nôtre 4,0) : pas de contact ;
    /// à 6,0 : contact tout de suite (instant 0), menace. Un délai qui court : pas d'examen.
    #[test]
    fn a_blast_next_to_us_is_a_threat() {
        let fx = |n: i32| Fx32::from_raw(n << 12);
        let mut params = PodParams::default();
        (params.blast.grow, params.blast.hold) = (8, 10);
        let at = |x: i32| {
            let mut pod = Pod::default();
            let slot = &mut pod.slots[0];
            (slot.state, slot.size) = (PodState::Blasting, 256);
            slot.blast.active = true;
            let ball = &mut slot.blast.balls[0];
            (ball.active, ball.radius, ball.center) =
                (true, fx(4), Vec3::new(fx(x), fx(3), Fx32::ZERO));
            pod
        };
        let here = Here {
            center: Vec3::ZERO,
            radius: fx(4),
            jump_pushes: 4,
        };
        let scan = |pod: &Pod, cooldown: i32| {
            let mut t = Threats {
                pod_cooldown: cooldown,
                ..Threats::default()
            };
            let arms = [
                Arms {
                    mine: false,
                    pod: Some((pod, &params)),
                    bomb: None,
                },
                Arms::default(),
            ];
            t.scan(here, arms);
            (t.pod, t.pod_min, t.pod_cooldown)
        };
        assert_eq!(scan(&at(10), 0), (false, 0x7FFFF, 0));
        assert_eq!(scan(&at(6), 0), (true, 0, 0));
        assert_eq!(scan(&at(6), 3), (false, i32::MAX, 2));
    }
}
