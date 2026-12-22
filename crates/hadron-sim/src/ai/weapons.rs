//! Les armes de l'IA (Phase 10, sous-étape 10.4, palier 5f) : l'attaque chargée, le pod, la
//! bombe, le pistolet, dans l'ordre du jeu, après le saut et la croix.
//!
//! Image : pour chaque arme, un sablier (le délai) ; quand il est vide et que l'arme est prête,
//! le pilote se demande si l'occasion est bonne, puis lance un dé. Une arme qui part retourne
//! le sablier, que le dé ait dit oui ou non. Une seule arme par tour : celles qui suivent ne
//! regardent plus rien si B, R, L ou X est déjà appuyé (`& 0x702`).
//!
//! En vrai : `AiDecideChargeAttack` (`0x02101B04`), `AiDecidePodThrow` (`0x021065C4`),
//! `AiDecideBombThrow` (`0x02102728`), `AiDecideGunShot` (`0x02103250`), dans le cas 3
//! d'`AiBrainThinkStep` `[CRA][code lu]`.

use hadron_fx::{Angle, Fx32, Vec3};

use super::combat::{Combat, Fighting, Scale, transform_dashing};
use super::senses::{damage_floor_below, predict_ground};
use super::steering::{camera_local, pad_toward, turn, turn_raw};
use super::threats::Glider;
use super::{Profile, percent, percent_fx};
use crate::Buttons;
use crate::Rand;
use crate::bomb::{Bomb, BombParams};
use crate::gun::{GunParams, Shooter};
use crate::hit::START_HP;
use crate::walk::SHOW_IDLE;

/// B, R, L, X : un de ces boutons déjà appuyé ce tour, et les armes suivantes se taisent.
const ARMED: u16 = 0x702;
/// X : l'attaque chargée ; L : le pod ; R : la bombe ; B : le pistolet.
const B: u16 = 0x002;
const X: u16 = 0x400;
const L: u16 = 0x200;
const R: u16 = 0x100;
/// `S + 0x2C`, bit 8 : la bombe est libre ; bit 4 : le pistolet.
const SHOW_BOMB: u16 = 0x8;
const SHOW_GUN: u16 = 0x4;
/// Le curseur de la bombe : la croix penche au-delà de ≈ 0,5 sur un axe (`0x7FF` exclu).
const CURSOR_TILT: i32 = 0x7FF;
/// `S + 0x2C`, bit `0x10` : un pod est disponible.
const SHOW_POD: u16 = 0x10;
/// Les bits de la croix.
const DPAD: u16 = 0x00F0;
/// Un pas de côté qui s'écarte de moins d'environ 22° de l'autre (cos ≈ `0xED6`) ne penche pas
/// la croix.
const STRAFE_COS: i32 = 0xED6;
/// Au plus 30 durées de charge du pod.
const MAX_CHARGE: usize = 30;
/// La classe 5 du mouvement de l'autre (sa Fusion pure, ou l'équivalent) : pas d'attaque chargée.
const FOE_BOOSTED: i32 = 5;

impl Combat {
    /// `AiDecideChargeAttack` (5f1) : X, si la fiche le permet, que son délai est écoulé (il se
    /// décompte sinon), que le tronc des commandes était libre (`S + 0x2C & 0x20`), X pas tenu
    /// au tour d'avant, aucune arme déjà appuyée, l'autre pas en classe 5, et que la prédiction
    /// de **son** attaque chargée touche (`+0x614`) ; sauf si l'autre est à terre et se relève
    /// avant qu'elle n'arrive (sa reprise `S₂ + 0x24` − 2 ≤ les pas de la touche). Alors le délai
    /// est reposé (fiche `+0x39C`) et un dé (la chance de la classe de l'autre) décide.
    pub(super) fn decide_charge(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut Rand,
    ) {
        if profile.can_charge == 0 {
            return;
        }
        if self.delays.charge > 0 {
            self.delays.charge -= 1;
            return;
        }
        let other = view.other.mover;
        let forecast = view.charge;
        let foe_motion = self.senses.foe_motion;
        if view.me.mover.show_flags & SHOW_IDLE == 0
            || last_pad.contains(Buttons::X)
            || self.buttons & ARMED != 0
            || foe_motion == FOE_BOOSTED
            || !forecast.would_hit
            || (other.down_flag && i32::from(other.countdown()) - 2 <= forecast.hit_steps)
        {
            return;
        }
        self.delays.charge = profile.charge_delay;
        let chance = usize::try_from(foe_motion)
            .ok()
            .and_then(|m| profile.charge_chance.get(m))
            .copied()
            .unwrap_or(0);
        if percent_fx(rand, chance) {
            self.buttons |= X;
        }
    }

    /// `AiDecidePodThrow` (5f2) : L. Une charge en cours d'abord (`+0x604`) : L tenu, et sa
    /// dernière image vide la croix. Puis le délai (décompté), un pod disponible
    /// (`S + 0x2C & 0x10`), L pas tenu au tour d'avant, aucune arme déjà appuyée, l'autre assez
    /// près (fiche `+0x288`), la manœuvre ([`Combat::weapon_maneuver_allows`]). Alors le délai reposé (fiche `+0x284`, mis à l'échelle), le pas de côté
    /// ([`strafe`]), la chance (pas de côté possible ou non, classe de l'autre, mise à l'échelle)
    /// et le dé ; s'il dit oui : L, la durée de charge tirée, et sans charge la croix du pas de
    /// côté.
    pub(super) fn decide_pod(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut Rand,
    ) {
        let ai = &profile.pod;
        if ai.allowed == 0 {
            return;
        }
        if self.pod_hold > 0 {
            self.pod_hold -= 1;
            if self.pod_hold < 1 {
                self.wish_dpad &= !DPAD;
            } else {
                self.buttons |= L;
            }
        }
        if self.delays.pod > 0 {
            self.delays.pod -= 1;
            return;
        }
        let me = view.me.mover;
        if me.show_flags & SHOW_POD == 0
            || last_pad.contains(Buttons::L)
            || self.buttons & ARMED != 0
            || ai.max_distance < self.senses.foe_flat_distance.raw()
            || !self.weapon_maneuver_allows(view)
        {
            return;
        }
        self.delays.pod = self.scaled(ai.retry, Scale::Divide, profile, me);
        let (possible, dpad) = strafe(profile, view, self.senses.foe_in_sight, rand);
        let table = if possible {
            &ai.chance_seen
        } else {
            &ai.chance_unseen
        };
        let chance = usize::try_from(self.senses.foe_motion)
            .ok()
            .and_then(|m| table.get(m))
            .copied()
            .unwrap_or(0);
        let chance = self.scaled(chance, Scale::Multiply, profile, me);
        if !percent_fx(rand, chance) {
            return;
        }
        self.buttons |= L;
        self.pod_hold = roll_charge(profile, view, rand);
        if self.pod_hold == 0 {
            self.wish_dpad = (self.wish_dpad & !DPAD) | dpad;
        }
    }

    /// `AiDecideBombThrow` (5f3) : R. Sa bombe en visée (`bombe + 0x10`) : le curseur est mené
    /// vers le point visé ([`bomb_target`]) avec la croix, qui ne sert alors qu'à cela
    /// ([`cursor_pad`]) ; arrivé assez près, la charge s'arrête (R lâché : la bombe part). Une
    /// charge en cours (`+0x5F4`) : décomptée, R tenu, sauf sous une balle qui arrive bientôt,
    /// une attaque chargée de l'autre qui le toucherait ou une menace (la charge s'arrête). Puis,
    /// comme le pod : le délai, la bombe libre (`S + 0x2C & 8`), R pas tenu au tour d'avant,
    /// aucune arme déjà appuyée, l'autre assez près, la manœuvre ; alors le délai reposé, la
    /// chance (l'autre en vue ou non) et le dé ; s'il dit oui : R et la durée de charge tirée
    /// (au moins celle de la fiche).
    pub(super) fn decide_bomb(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut Rand,
    ) {
        let ai = &profile.bomb;
        if ai.allowed == 0 {
            return;
        }
        let me = view.me.mover;
        let arms = view.arms[0].bomb;
        if let Some((bomb, params)) = arms.filter(|(b, _)| b.aiming == 1) {
            let target = self.bomb_target(profile, view, bomb, params);
            let (near, dpad) = cursor_pad(bomb.cursor, target, params.ai_reach, view.me.camera);
            self.wish_dpad = dpad;
            if near {
                self.bomb_hold = 0;
                return;
            }
        }
        if self.bomb_hold > 0 {
            self.bomb_hold -= 1;
            let bullet = self.bullet_hit_steps;
            let soon = bullet >= 0 && bullet <= 2 * view.here.jump_pushes;
            if !soon && !view.other_charge.would_hit && !self.threats.pod && !self.threats.bomb {
                self.buttons |= R;
            } else {
                self.bomb_hold = 0;
            }
            return;
        }
        if self.delays.bomb > 0 {
            self.delays.bomb -= 1;
            return;
        }
        if me.show_flags & SHOW_BOMB == 0
            || last_pad.contains(Buttons::R)
            || self.buttons & ARMED != 0
            || ai.max_distance < self.senses.foe_flat_distance.raw()
            || !self.weapon_maneuver_allows(view)
        {
            return;
        }
        self.delays.bomb = self.scaled(ai.retry, Scale::Divide, profile, me);
        let table = if self.senses.foe_in_sight {
            &ai.chance_seen
        } else {
            &ai.chance_unseen
        };
        let chance = usize::try_from(self.senses.foe_motion)
            .ok()
            .and_then(|m| table.get(m))
            .copied()
            .unwrap_or(0);
        let chance = self.scaled(chance, Scale::Multiply, profile, me);
        if !percent_fx(rand, chance) {
            return;
        }
        self.buttons |= R;
        let charge = arms.map_or(0, |(_, params)| {
            pick_bomb_charge(profile, params, self, rand)
        });
        self.bomb_hold = charge.max(ai.min_charge);
    }

    /// Ce que la manœuvre en cours permet au pod et à la bombe (même règle) : hors manœuvre et
    /// en marche, sans menace ni sol qui blesse devant ; au saut (2), de même, sauf pendant un
    /// airdash complet tenu ou sous une balle qui arrive avec un airdash en réserve ; à l'esquive
    /// (3) jamais ; à l'airdash d'attaque et à la fuite (4, 5) seulement pendant l'élan de
    /// transformation, sans regarder les menaces.
    fn weapon_maneuver_allows(&self, view: &Fighting) -> bool {
        let me = view.me.mover;
        let calm = !self.threats.bomb && !self.threats.pod && !self.senses.damage_floor_ahead;
        match self.maneuver {
            0 | 1 => calm,
            2 => !self.airdash_blocks_weapon(view) && calm,
            4 | 5 => transform_dashing(me),
            _ => false,
        }
    }

    /// `AiBombAimTarget` (`0x02102F50`) : où mener le curseur. La durée du vol de l'obus : la
    /// distance à plat de son point d'arrêt prévu au curseur (en visée) ou au point d'arrêt
    /// prévu de l'autre, divisée par la vitesse de l'obus (bloc au sol ou en l'air selon
    /// « en l'air » du cerveau). La place prévue de l'autre : son point d'arrêt, ou, s'il est à
    /// terre, sa place après (délai de visée + vol) pas. Puis décalée de l'avance de la fiche
    /// selon le mode de visée : 0 où il marche, 1 vers nous, 2 loin de nous, 3 et 4 de biais.
    fn bomb_target(
        &self,
        profile: &Profile,
        view: &Fighting,
        bomb: &Bomb,
        params: &BombParams,
    ) -> Vec3 {
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let other = view.other;
        let predict = |steps: i32| {
            let at = predict_ground(
                other.mover,
                other.center,
                other.accel,
                other.max_speed,
                other.held,
                steps,
            );
            flat(at)
        };
        let here = flat(self.senses.stop_point);
        let there = if bomb.aiming == 1 {
            flat(bomb.cursor)
        } else {
            predict(0)
        };
        let speed = params.block(self.senses.airborne).speed;
        let flight = here.distance(there).div(speed).raw();
        let there = if other.mover.down_flag {
            let steps = (i32::from(params.aim_delay)
                .wrapping_add(flight)
                .wrapping_add(0xFFF))
                / 0x1000;
            predict(steps)
        } else {
            predict(0)
        };
        let ai = &profile.bomb;
        let dir = match ai.aim_mode {
            0 => other.mover.walker.direction,
            1 => here - there,
            2 => there - here,
            3 => turn_raw(there - here, -0xFC2, -0x2C7),
            4 => turn_raw(there - here, 0xFC2, -0x2C7),
            // (Un autre mode laisse la direction non initialisée dans le jeu. Sans effet : les
            // 323 fiches ont les modes 0 à 4, test `content::every_bomb_aim_mode_is_known`.)
            _ => Vec3::ZERO,
        };
        let dir = flat(dir);
        let dir = if dir.is_nonzero() {
            dir.normalize()
        } else {
            dir
        };
        Vec3::mul_add(Fx32::from_raw(ai.aim_lead), dir, there)
    }

    /// `AiDecideGunShot` (5f4) : B, ou le tir sauté (manœuvre 6, A). Si la fiche le permet, que
    /// le délai est écoulé (décompté sinon), le pistolet libre (`S + 0x2C & 4`), B pas tenu au
    /// tour d'avant et aucune arme déjà appuyée : la touche prédite d'un tir qui partirait
    /// maintenant ([`Combat::shot_while_moving`], `+0x30`) ; la manœuvre (comme le pod, mais
    /// sans regarder les menaces : un sol qui blesse devant ou là où le tir le laisserait
    /// l'arrête). Alors :
    /// 1. le délai reposé (fiche `+0x134`, mis à l'échelle) ;
    /// 2. le tir qui suit une manœuvre (`+0x5EC`) : au hasard s'il toucherait et que la boîte
    ///    de l'autre est ouverte, B tout de suite ; oublié dans tous les cas ;
    /// 3. le danger : si son invulnérabilité finit avant la fin du tir (sa durée, plus deux
    ///    poussées de saut au sol), une balle qui arrive pendant ce temps, un pod ou une bombe
    ///    de l'autre qui le toucherait donnent une chance de renoncer (le dé est lancé même sans
    ///    danger) : le délai reposé au plafond + 1 ;
    /// 4. les chances des trois manières ([`Combat::gun_chances`]) et les dés : en l'air, la
    ///    courbe puis la classe ; au sol, les deux courbes, puis la classe de la manière retenue
    ///    (le tir sauté seulement si sa courbe a dit oui et qu'il peut sauter).
    pub(super) fn decide_gun(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut Rand,
    ) {
        let ai = &profile.gun;
        if ai.allowed == 0 {
            return;
        }
        if self.delays.gun > 0 {
            self.delays.gun -= 1;
            return;
        }
        let me = view.me.mover;
        let Some(gun) = view.gun else {
            return;
        };
        if me.show_flags & SHOW_GUN == 0
            || last_pad.contains(Buttons::B)
            || self.buttons & ARMED != 0
        {
            return;
        }
        let end = self.shot_while_moving(view, gun);
        let go = match self.maneuver {
            0..=2 => {
                if self.maneuver == 2 && self.airdash_blocks_weapon(view) {
                    return;
                }
                !self.senses.damage_floor_ahead
                    && !damage_floor_below(view.world, end, view.me.steady)
            }
            4 | 5 => transform_dashing(me),
            _ => false,
        };
        if !go {
            return;
        }
        let airborne = usize::from(self.senses.airborne);
        self.delays.gun = self.scaled(ai.retry[airborne], Scale::Divide, profile, me);
        if self.moving.shot_after > 0 {
            let chance = self.moving.shot_after;
            self.moving.shot_after = 0;
            if !view.other_closed && self.shot_hit_steps > 0 && percent(rand, chance) {
                self.buttons |= B;
                return;
            }
        }
        let mut lasting = shot_duration(gun.params, self.senses.airborne);
        if !self.senses.airborne {
            lasting += view.here.jump_pushes * 2;
        }
        if i32::from(view.guard) <= lasting {
            let mut chance = 0;
            let bullet = self.bullet_hit_steps;
            if bullet >= 0 && bullet <= lasting && profile.react_percent[0] > 0 {
                chance = profile.react_percent[0];
            }
            let still = Glider::new(view.here, Vec3::ZERO, lasting.wrapping_shl(12));
            if still.meets_pod(view.arms[1]).is_some() {
                chance = chance.max(profile.react_percent[2]);
            }
            if still.meets_bomb(view.arms[1]).is_some() {
                chance = chance.max(profile.react_percent[2]);
            }
            if percent(rand, chance) {
                let cap = profile.gun_delay_cap[airborne].wrapping_add(1);
                self.delays.gun = self.scaled(cap, Scale::Divide, profile, me);
                return;
            }
        }
        let [curve, class] = self.gun_chances(profile, view, gun);
        if me.walker.flag == 2 {
            if percent_fx(rand, curve[2]) && percent_fx(rand, class[2]) {
                self.buttons |= B;
            }
            return;
        }
        let ground = percent_fx(rand, curve[0]);
        let jumped = percent_fx(rand, curve[1]);
        let can_jump = jumped && me.show_flags & 2 != 0 && !last_pad.contains(Buttons::A);
        let (chance, jump) = match (ground, can_jump) {
            (true, true) => (class[0].max(class[1]), class[0] < class[1]),
            (true, false) => (class[0], false),
            (false, true) => (class[1], true),
            (false, false) => (0, false),
        };
        if !percent_fx(rand, chance) {
            return;
        }
        if jump {
            self.maneuver = 6;
            self.a_hold = ai.jump_height.wrapping_mul(view.here.jump_pushes * 3) >> 8;
            self.buttons |= Buttons::A.bits();
        } else {
            self.buttons |= B;
        }
    }

    /// Au saut (2), le pod, la bombe et le pistolet se taisent pendant un airdash complet tenu
    /// ou sous une balle qui arrive avec un airdash en réserve.
    fn airdash_blocks_weapon(&self, view: &Fighting) -> bool {
        let me = view.me.mover;
        let full = me.walker.flag == 2
            && me.airdashes == view.mover_params.airdash.count
            && self.a_hold > 0;
        full || (self.bullet_hit_steps >= 0 && me.airdashes > 0)
    }

    /// `AiPredictShotHitsWhileMoving` (`0x0210415C`) : le Robo continue sa course pendant le
    /// tir (au sol sur son élan ; en l'air, il descend de la descente d'un tir en l'air) ; en
    /// combien de pas toucherait la première salve, partie du centre de son corps avancé du
    /// délai du tir (`+0x30`, avec ce délai ; 0 : aucune) ; et où le tir le laisse : avancé
    /// jusqu'à la dernière salve, arrêté par un mur, sinon encore de la vulnérabilité (et de
    /// l'attente de la dernière salve au sol).
    fn shot_while_moving(&mut self, view: &Fighting, gun: Shooter) -> Vec3 {
        let me = view.me.mover;
        let center = view.me.center;
        let air = me.walker.flag == 2;
        let params = gun.params;
        let block = if air { &params.air } else { &params.ground };
        let velocity = if air {
            Vec3::new(Fx32::ZERO, -view.mover_params.shot_descent, Fx32::ZERO)
        } else {
            me.walker.velocity
        };
        let along =
            |steps: i32, from: Vec3| Vec3::mul_add(Fx32::from_raw(steps << 12), velocity, from);
        let startup = i32::from(block.startup);
        let first_muzzle = along(startup, center);
        let first = Shooter {
            muzzle: first_muzzle,
            airborne: air,
            ..gun
        }
        .shot_steps(view.other.center, view.other_radius, view.world);
        self.shot_hit_steps = if first != 0 { first + startup } else { 0 };
        let volleys = i32::from(block.interval) * (i32::from(block.volleys) - 1);
        let last_muzzle = along(volleys, first_muzzle);
        let recovery = (i32::from(block.recovery) * i32::from(params.stun_time)) >> 8;
        match view.world.cast_ray(center, last_muzzle) {
            Some(hit) if air => {
                let lift = center.y - me.walker.position.y;
                Vec3::new(hit.point.x, hit.point.y + lift, hit.point.z)
            }
            Some(hit) => hit.point,
            None if air => along(recovery, last_muzzle),
            None => along(i32::from(params.last_volley_wait) + recovery, last_muzzle),
        }
    }

    /// Les chances des trois manières de tirer (0 au sol, 1 sauté, 2 en l'air ; au sol les deux
    /// premières, en l'air la dernière) : la courbe selon la distance de l'autre (droite entre
    /// deux points, mise à l'échelle), et la chance par classe de l'autre selon que le tir de
    /// cette manière toucherait (la première salve, `+0x30` ; sauté : depuis le haut du saut,
    /// plus la montée) ou non. Une touche contre un autre qui marche en classe 3 plus loin que
    /// sa marche ne dure compte comme la classe 0 ; contre un autre à terre, la classe 5 s'il se
    /// relève avant la touche ou avant la fin du tir.
    fn gun_chances(&self, profile: &Profile, view: &Fighting, gun: Shooter) -> [[i32; 3]; 2] {
        let ai = &profile.gun;
        let me = view.me.mover;
        let air = me.walker.flag == 2;
        let distance = self.senses.foe_flat_distance.raw();
        let other = view.other.mover;
        let (mut curves, mut classes) = ([0; 3], [0; 3]);
        for way in 0..3 {
            if (way == 2) != air {
                continue;
            }
            let (d, c) = (ai.curve_distance[way], ai.curve_chance[way]);
            for seg in 0..2 {
                if d[seg] <= distance && distance <= d[seg + 1] && d[seg + 1] != d[seg] {
                    let t =
                        Fx32::from_raw(distance - d[seg]).div(Fx32::from_raw(d[seg + 1] - d[seg]));
                    let rise = (i64::from(c[seg + 1] - c[seg]) * i64::from(t.raw()) + 0x800) >> 12;
                    let chance = c[seg].wrapping_add(rise as i32);
                    curves[way] = self.scaled(chance, Scale::Multiply, profile, me);
                    break;
                }
            }
            let steps = if way == 1 {
                let rise = view
                    .mover_params
                    .jump
                    .height
                    .raw()
                    .wrapping_mul(ai.jump_height)
                    >> 8;
                let top = view.me.center + Vec3::new(Fx32::ZERO, Fx32::from_raw(rise), Fx32::ZERO);
                let hit = Shooter {
                    muzzle: top,
                    airborne: true,
                    ..gun
                }
                .shot_steps(view.other.center, view.other_radius, view.world);
                if hit > 0 {
                    hit + (ai.jump_height.wrapping_mul(view.here.jump_pushes * 3) >> 8)
                } else {
                    hit
                }
            } else {
                self.shot_hit_steps
            };
            let motion = self.senses.foe_motion;
            let class = if steps < 1 {
                Some((&ai.chance_miss[way], motion))
            } else {
                let motion = if motion == 3 && self.senses.foe_motion_count + 2 < steps {
                    0
                } else {
                    motion
                };
                let lag = i32::from(other.countdown());
                let class = if !other.down_flag {
                    motion
                } else if steps >= lag - 1 || lag < shot_duration(gun.params, way != 0) {
                    5
                } else {
                    motion
                };
                Some((&ai.chance_hit[way], class))
            };
            if let Some((table, class)) = class
                && let Some(&chance) = usize::try_from(class).ok().and_then(|c| table.get(c))
            {
                classes[way] = self.scaled(chance, Scale::Multiply, profile, me);
            }
        }
        [curves, classes]
    }

    /// `AiDecideFusionTouch` (`0x0210717C`, 5f5) : toucher l'écran (la Fusion pure), si sa jauge
    /// est prête, qu'il n'avait pas touché au tour d'avant, et que l'autre n'est ni
    /// invulnérable ni à terre ; et qu'une des quatre règles de la fiche est remplie (chacune de
    /// ses conditions non nulles : ses PV, ceux de l'autre, les secondes de combat, son attaque
    /// chargée qui toucherait, son tir qui toucherait, `+0x30`).
    pub(super) fn fusion_touch(&self, profile: &Profile, view: &Fighting) -> bool {
        let other = view.other;
        if !view.soul_ready || self.last_touch || other.guard >= 1 || other.mover.down_flag {
            return false;
        }
        let percent = |hp: i32| hp.wrapping_mul(100) / START_HP;
        let [mine, theirs] = view.hp.map(percent);
        profile
            .fusion_rules
            .iter()
            .any(|&[me, foe, time, charge, shot]| {
                [me, foe, time, charge, shot].iter().any(|&b| b != 0)
                    && (me == 0 || mine <= i32::from(me))
                    && (foe == 0 || theirs <= i32::from(foe))
                    && (time == 0 || i32::from(time) <= view.elapsed)
                    && (charge == 0 || view.charge.would_hit)
                    && (shot == 0 || self.shot_hit_steps != 0)
            })
    }
}

/// `GunShotDurationSteps` (`0x02103A28`) : la durée d'un tir (bloc au sol ou en l'air) :
/// intervalle × salves + délai + vulnérabilité × étourdissement du corps (8.8).
fn shot_duration(params: &GunParams, air: bool) -> i32 {
    let block = if air { &params.air } else { &params.ground };
    i32::from(block.interval) * i32::from(block.volleys)
        + i32::from(block.startup)
        + ((i32::from(block.recovery) * i32::from(params.stun_time)) >> 8)
}

/// `AiSteerPadToward` (`0x02102E24`) : la croix qui mène le curseur de `from` vers `to`, à plat
/// et vue de la caméra (seuil ≈ 0,5) ; rend (assez près, croix). Assez près : à `reach` ou
/// moins. Aucune croix si les deux points sont confondus.
fn cursor_pad(from: Vec3, to: Vec3, reach: Fx32, camera: Angle) -> (bool, u16) {
    let d = to - from;
    let d = Vec3::new(d.x, Fx32::ZERO, d.z);
    if !d.is_nonzero() {
        return (false, 0);
    }
    if d.length().raw() <= reach.raw() {
        return (true, 0);
    }
    let local = camera_local(d.normalize(), camera);
    if !local.is_nonzero() {
        return (false, 0);
    }
    let local = local.normalize();
    let (x, z) = (local.x.raw(), local.z.raw());
    let bits = [
        (x < -CURSOR_TILT, 0x20),
        (x > CURSOR_TILT, 0x10),
        (z < -CURSOR_TILT, 0x40),
        (z > CURSOR_TILT, 0x80),
    ];
    let dpad = bits
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |dpad, (_, bit)| dpad | bit);
    (false, dpad)
}

/// `AiPickBombCharge` (`0x0210318C`) : la durée de charge de la bombe, tirée au hasard selon les
/// poids de la fiche (`+0x254`, octets signés) pour 1 à n pas (n : les pas de charge du bloc
/// au sol ou en l'air selon « en l'air » du cerveau, au plus 30) ; 1 si les poids sont tous
/// nuls ; 0 pour une bombe qui ne se charge pas.
fn pick_bomb_charge(profile: &Profile, params: &BombParams, c: &Combat, rand: &mut Rand) -> i32 {
    let block = params.block(c.senses.airborne);
    if !block.charge {
        return 0;
    }
    let n = usize::from(block.charge_steps).min(MAX_CHARGE);
    let weights = &profile.bomb.charge_weights[..n];
    let total = weights
        .iter()
        .fold(0i32, |t, &w| t.wrapping_add(i32::from(w)));
    if total == 0 {
        return 1;
    }
    let mut left = i32::from(rand.draw(u32::from(total as u16))) + 1;
    for (i, &w) in weights.iter().enumerate() {
        if i32::from(w) >= left {
            return i as i32 + 1;
        }
        left -= i32::from(w);
    }
    1
}

/// `AiStrafePadDirection` (`0x02106834`) : un pas de côté avant le lancer du pod. La direction
/// de l'autre, à plat ; chacun des deux angles de la fiche (s'il est positif) la tourne, et le
/// pas est possible si un rayon de son centre sur la longueur du pas ne touche rien. Puis
/// l'angle retenu : l'autre en vue, un angle au hasard entre −angle 2 et +angle 1 (le pas est
/// alors toujours possible) ; sinon le premier angle non nul. Retourné si le pod se lance en
/// arrière (inclinaison au sol entre 90° et 270°) ; la croix ne penche que s'il s'écarte assez
/// de l'autre. Rend (pas possible, croix).
fn strafe(profile: &Profile, view: &Fighting, in_sight: bool, rand: &mut Rand) -> (bool, u16) {
    let ai = &profile.pod;
    let center = view.me.center;
    let toward = view.other.center - center;
    let toward = Vec3::new(toward.x, Fx32::ZERO, toward.z);
    if !toward.is_nonzero() {
        return (false, 0);
    }
    let toward = toward.normalize();
    let [first, second] = ai.strafe_angles;
    let length = Fx32::from_raw(ai.strafe_length);
    let free = |angle: i16| {
        let end = Vec3::mul_add(length, turn(toward, Angle::from_raw(angle as u16)), center);
        view.world.cast_ray(center, end).is_none()
    };
    let mut possible = false;
    for angle in [first, second] {
        if angle > 0 && free(angle) {
            possible = true;
        }
    }
    let angle = if in_sight {
        possible = true;
        let span = (i32::from(first) + i32::from(second)) as i16 as i32 + 1;
        let drawn = i32::from(rand.draw(u32::from(span as u16)));
        (drawn - i32::from(second)) as i16
    } else if first == 0 && second == 0 {
        return (possible, 0);
    } else if first != 0 {
        first
    } else {
        second
    };
    let mut dir = turn(toward, Angle::from_raw(angle as u16));
    let backward = view.arms[0]
        .pod
        .is_some_and(|(_, params)| (0x4001..0xC000).contains(&params.tilt[0]));
    if backward {
        dir = Vec3::ZERO - dir;
    }
    let dpad = if toward.dot(dir).raw() < STRAFE_COS {
        pad_toward(dir, view.me.camera)
    } else {
        0
    };
    (possible, dpad)
}

/// `AiRollPodChargeSteps` (`0x02106FA4`) : la durée de charge du pod, tirée au hasard selon les
/// poids de la fiche (`+0x2C4`) pour 1 à n pas (n : les pas de charge du pod, au plus 30) ; 1
/// si les poids sont tous nuls ; 0 pour un pod qui ne se charge pas.
fn roll_charge(profile: &Profile, view: &Fighting, rand: &mut Rand) -> i32 {
    let Some((_, params)) = view.arms[0].pod else {
        return 0;
    };
    if !params.charge {
        return 0;
    }
    let weights = &profile.pod.charge_weights[..usize::from(params.charge_steps).min(MAX_CHARGE)];
    let total = weights.iter().fold(0i32, |t, &w| t.wrapping_add(w));
    if total == 0 {
        return 1;
    }
    let mut left = i32::from(rand.draw(u32::from(total as u16))) + 1;
    for (i, &w) in weights.iter().enumerate() {
        if w >= left {
            return i as i32 + 1;
        }
        left -= w;
    }
    1
}
