//! L'attaque chargée (X) (Phase 8, sous-étape 3, EXP-031). Écrite à partir du code lu
//! (`UpdateRobo`, `0x020F5050`, sous-état 8 ; rien de copié) et des films
//! `tools/bizhawk-lua/pickup_film.lua` (scènes `charge*`).
//!
//! Image : un sprint en trois temps. Le Robo prend un court **élan** (phase 0), **fonce** sur
//! l'adversaire (phase 1), puis **freine** (phase 2). Pendant l'élan et la ruée, il corrige sa
//! direction vers l'adversaire, d'un petit angle à la fois, comme une tête chercheuse un peu
//! raide. Pendant la ruée seulement, une **boule** placée devant lui peut toucher
//! l'adversaire : le coup (genre 5) est glissé directement dans sa boîte aux lettres, une
//! seule fois par attaque, et le Robo s'arrête net un pas.
//!
//! Ce n'est pas un script (H-007 réfutée) : les réglages sont une fiche fixe
//! ([`ChargeParams`], tirée de `body + 0x270..0x2A3`), lue par du code natif.
//!
//! Correspondance avec l'état du jeu (`S` = l'état du Robo) : phase `S + 5`, « a déjà
//! touché » `S + 6`, pas d'arrêt `S + 0x18`, durée de la phase `S + 0x22`, pas restants
//! `S + 0x24`, direction de la ruée `S + 0xC4`. L'objet du Robo est `S + 0x304`.
//!
//! Pas écrit (son, dessin) : drapeaux d'affichage (`objet + 0x750`, `S + 0x2A`, `[r5 + 0x14]`,
//! `[r5 + 0x18]`), traînée tous les deux pas (`0x020F0B10`), son et effet de la touche ;
//! effets des bits par phase de `flags` et de `phase_bits_272` `[INCONNU]` ; l'attaque en
//! l'air des corps dont `body + 0x1FA` = 2 (`UG_05`), dont la fiche n'est pas trouvée.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::bomb::Sphere;
use crate::camera::angle_between;
use crate::hit::Mailbox;

/// Le genre des coups de l'attaque chargée (`[boîte + 2]` = 5) `[CRA][CONFIRMÉ EXP-031]`.
pub const CHARGE_KIND: i16 = 5;

/// L'état d'animation de l'attaque : la case 32 de la table (`ATK_…`)
/// `[CRA][CONFIRMÉ EXP-031]`.
pub const ATTACK_STATE: i32 = 32;

/// L'état d'animation de la variante (`alt_animation` = 2) : la case 37 `[CRA]` code lu,
/// jamais vu (aucune fiche).
pub const ALT_ATTACK_STATE: i32 = 37;

/// L'état d'animation à la fin de l'attaque (11, `STANCE`) `[CRA][CONFIRMÉ EXP-031]`.
pub const END_STATE: i32 = 11;

/// Le nombre de phases (élan, ruée, fin).
pub const PHASES: usize = 3;

/// La phase où la boule peut toucher (la ruée).
const STRIKING_PHASE: i8 = 1;

/// Bit 3 des drapeaux : pas de test de touche.
const NO_STRIKE: i16 = 0x8;

/// Chaque phase occupe 10 images de l'animation (`0xA000` en fx32).
const FRAMES_PER_PHASE: i32 = 10;

/// Valeur fixe rangée en `+0x2E` de la boîte aux lettres par la touche (rôle `[INCONNU]`).
const MAIL_2E: u16 = 100;

/// Les réglages d'une attaque, tirés de la fiche `body` (`hadron_assets::tuning`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ChargeParams {
    /// `body + 0x270` : bit 3 = pas de test de touche ; bits 0 à 2 : un par phase, le Robo
    /// rougeoie pendant cette phase ([`ChargeParams::glows`]).
    pub flags: i16,
    /// `body + 0x272` : un bit par phase : pendant cette phase, le **dessin est figé** (la
    /// copie de la position `S + 0x88` n'est pas refaite, l'image de l'animation est reposée,
    /// `0x020F9BD0` ; le Robo passe aussi à l'alpha 16, `0x020F4B40`, EXP-048), comme l'élan
    /// d'airdash des corps à `body + 0x1BE` ≠ 0 (EXP-025)
    /// `[CRA]` code lu (`0x020F7BF8`, `0x020F9828`, `0x020F9B48`, `0x020F9BB4`). Ça ne touche
    /// que le dessin, donc les points tirés de la pose (centre du corps : poussée, touches).
    pub frozen_phases: i16,
    /// `body + 0x276` : à 2, animation 37 au lieu de 32.
    pub alt_animation: i16,
    /// Les dégâts effectifs (`s16 [objet + 0x7A2]`) : `body + 0x274` × facteur de `cmn001`
    /// (161 pour `SP_07` propre).
    pub damage: i16,
    /// `body + 0x278` : vitesse de la projection (fx32, recopiée telle quelle).
    pub knock_speed: i32,
    /// `body + 0x27C` : angle de la projection (crans).
    pub knock_angle: u16,
    /// `body + 0x27E` : virage maximal par pas vers l'adversaire (crans).
    pub max_turn: u16,
    /// `body + 0x280` : vitesse de chaque phase.
    pub phase_speed: [Fx32; PHASES],
    /// `body + 0x28C` : durée de chaque phase, en pas.
    pub phase_steps: [i16; PHASES],
    /// `body + 0x292` : inclinaison de la vitesse de chaque phase.
    pub phase_angle: [Angle; PHASES],
    /// `body + 0x298` : rayon de la boule de l'attaque.
    pub sphere_radius: Fx32,
    /// `body + 0x29C` : avance de la boule le long de la direction.
    pub sphere_forward: Fx32,
    /// `body + 0x2A0` : hauteur ajoutée au centre de la boule.
    pub sphere_lift: Fx32,
}

impl ChargeParams {
    /// Le dessin est figé pendant la phase `phase` (bit de `body + 0x272`).
    pub fn freezes(&self, phase: i8) -> bool {
        (0..PHASES as i8).contains(&phase) && self.frozen_phases >> phase & 1 != 0
    }

    /// Le Robo rougeoie-t-il pendant la phase `phase` ? Bit de la phase dans `body + 0x270`
    /// (bits 0 à 2) : `UpdateRobo` appelle alors `ChargeGlow` (`0x020F4C2C`) avant le dessin
    /// `[CRA][code lu ; EXP-049]` (`SP_07` : 2, la ruée).
    pub fn glows(&self, phase: i8) -> bool {
        (0..PHASES as i8).contains(&phase) && self.flags >> phase & 1 != 0
    }

    /// L'état d'animation joué pendant l'attaque.
    pub fn animation_state(&self) -> i32 {
        if self.alt_animation == 2 {
            ALT_ATTACK_STATE
        } else {
            ATTACK_STATE
        }
    }

    /// La boule de l'attaque (`0x020E5080`) `[CRA]` code lu : la direction ramenée à plat et
    /// à une longueur de 1, le centre avancé de `sphere_forward` le long d'elle (produit
    /// **tronqué**, `VEC_MultAdd`), puis relevé de `sphere_lift`.
    pub fn sphere(&self, center: Vec3, heading: Vec3) -> Sphere {
        let flat = Vec3::new(heading.x, Fx32::ZERO, heading.z).normalize_or_up();
        let mut at = Vec3::mul_add(self.sphere_forward, flat, center);
        at.y = Fx32::from_raw(at.y.raw().wrapping_add(self.sphere_lift.raw()));
        Sphere {
            center: at,
            radius: self.sphere_radius,
        }
    }
}

/// Ce que l'attaque lit hors d'elle pendant un pas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChargeView {
    /// La direction à plat vers l'adversaire, calculée au début d'`UpdateRobo`
    /// (`sp + 0x178` : `NormalizeOrUp([S + 0x100] − S + 0x70)`, hauteur à 0).
    pub toward_foe: Vec3,
    /// Notre point visé (`[objet + 4]`), centre de notre boule.
    pub center: Vec3,
    /// La boule de touche de l'adversaire (`0x020E5104` : son point visé, `body + 0x23C`).
    pub foe_sphere: Sphere,
    /// Nous voyons l'adversaire (`S + 0` ≠ 0).
    pub sees_foe: bool,
    /// L'adversaire est protégé (`[S₂ + 9]` ≠ 0) : la boule ne le touche pas.
    pub foe_guarded: bool,
}

/// Ce qu'un pas de l'attaque rend au Robo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChargeStep {
    /// La nouvelle vitesse (`S + 0x7C`), ou `None` : on garde celle du pas d'avant (le pas qui
    /// change de phase n'y touche pas).
    pub velocity: Option<Vec3>,
    /// La nouvelle horloge d'animation (`S + 0x5C`), ou `None` : inchangée.
    pub clock: Option<i32>,
    /// Le jeu écrit `S + 1` = 2 (« en l'air » ; l'intégration remet 1 au sol).
    pub lift_off: bool,
    /// L'attaque est finie : retour au sous-état 0, état d'animation [`END_STATE`].
    pub finished: bool,
    /// L'attaque vient de toucher (un coup a été déposé dans la boîte de l'adversaire).
    pub struck: bool,
    /// La ruée laisse une trace à ce pas (un `GUN_KABE_HIT` aux pieds du Robo, appel 8 de
    /// `RoboEffectSpawn`, `0x020F7AA4`–`0x020F7AC8`) : en ruée, sans le bit 3 des drapeaux,
    /// touche ou pas, un pas sur deux (pas restants `S + 0x24` impairs, avant leur décompte)
    /// `[CRA][code lu ; CONFIRMÉ EXP-046]` (scènes `charge`, `charge_loin`).
    pub trail: bool,
}

/// Une attaque en cours (sous-état 8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charge {
    /// La phase (`S + 5`) : 0, 1 ou 2.
    pub phase: i8,
    /// L'attaque a déjà touché (`S + 6`) : une seule touche par attaque.
    pub struck: bool,
    /// Pas d'arrêt restants (`S + 0x18`) : vitesse nulle tant qu'il en reste.
    pub stop: u16,
    /// Durée de la phase (`S + 0x22`).
    pub duration: i16,
    /// Pas restants dans la phase (`S + 0x24`).
    pub left: i16,
    /// Direction de la ruée (`S + 0xC4`).
    pub heading: Vec3,
    /// Pas un champ du jeu : l'état d'animation choisi par la fiche à l'entrée
    /// ([`ChargeParams::animation_state`]), pour le chef d'orchestre.
    pub animation: i32,
    /// Pas un champ du jeu : l'attaque est celle **en l'air** (fiche `cmn001 + 0x84` dans
    /// `[objet + 0x730]`, EXP-037) ; ses pas lisent [`ChargeInput::air_params`].
    pub air: bool,
}

/// Ce que le Robo fournit à son attaque pendant un pas (hors de `Mover`), en plus de la
/// direction vers l'adversaire qu'il calcule lui-même.
#[derive(Debug)]
pub struct ChargeInput<'a> {
    pub params: &'a ChargeParams,
    /// L'attaque en l'air, pour un corps à `body + 0x1FA` = 2 (`UG_05`) ; `None` : X en l'air
    /// ne fait rien (EXP-037).
    pub air_params: Option<&'a ChargeParams>,
    /// Notre point visé (`[objet + 4]`, celui du pas précédent).
    pub center: Vec3,
    /// La boule de touche de l'adversaire.
    pub foe_sphere: Sphere,
    /// Nous voyons l'adversaire (`S + 0`).
    pub sees_foe: bool,
    /// L'adversaire est protégé (`[S₂ + 9]` ≠ 0).
    pub foe_guarded: bool,
    /// La boîte aux lettres de l'adversaire.
    pub foe_mail: &'a mut Mailbox,
}

impl Charge {
    /// L'entrée dans l'attaque (`0x020F6400..0x020F647C`, X appuyé au sol) `[CRA]` code lu :
    /// phase 0, durée de la phase 0, direction **à plat de nous vers l'adversaire** (positions
    /// `S + 0x70`), ramenée à une longueur de 1. Le jeu écrit aussi `S + 1` = 2.
    pub fn start(position: Vec3, foe_position: Vec3, params: &ChargeParams) -> Self {
        let mut toward = foe_position - position;
        toward.y = Fx32::ZERO;
        let steps = params.phase_steps[0];
        Self {
            phase: 0,
            struck: false,
            stop: 0,
            duration: steps,
            left: steps,
            heading: toward.normalize_or_up(),
            animation: params.animation_state(),
            air: false,
        }
    }

    /// L'entrée dans l'attaque en l'air (même code d'entrée, `0x020F6424`, avec la fiche
    /// `cmn001 + 0x84`) `[CRA][CONFIRMÉ EXP-037]`.
    pub fn start_air(position: Vec3, foe_position: Vec3, params: &ChargeParams) -> Self {
        Self {
            air: true,
            ..Self::start(position, foe_position, params)
        }
    }

    /// L'horloge d'animation que ce pas écrira (`S + 0x5C`) : 10 images par phase, au
    /// prorata des pas écoulés (`FX_Div`) ; `None` au pas qui change de phase ou qui finit
    /// (l'horloge n'est pas touchée).
    pub fn clock(&self) -> Option<i32> {
        if self.left <= 0 {
            return None;
        }
        let done = (i32::from(self.duration) - i32::from(self.left)).wrapping_mul(FRAMES_PER_PHASE);
        let part = Fx32::from_raw(done << 12).div(Fx32::from_raw(i32::from(self.duration) << 12));
        Some(
            i32::from(self.phase)
                .wrapping_mul(FRAMES_PER_PHASE << 12)
                .wrapping_add(part.raw()),
        )
    }

    /// Ce pas finit l'attaque (dernière phase épuisée).
    pub fn ends_now(&self) -> bool {
        self.left <= 0 && self.phase >= 2
    }

    /// Un pas de l'attaque (`0x020F77CC..0x020F7BF4`) `[CRA]` code lu, vérifié sur les films
    /// (EXP-031, relevé 2). `mail` = la boîte aux lettres de l'adversaire.
    pub fn step(
        &mut self,
        view: &ChargeView,
        params: &ChargeParams,
        mail: &mut Mailbox,
    ) -> ChargeStep {
        let mut out = ChargeStep {
            velocity: None,
            clock: None,
            lift_off: false,
            finished: false,
            struck: false,
            trail: false,
        };
        if self.left <= 0 {
            // Phase finie : la suivante (la vitesse reste celle du pas d'avant), ou la fin.
            if self.phase < 2 {
                self.phase += 1;
                let steps = params.phase_steps[self.phase as usize];
                self.left = steps;
                self.duration = steps;
                out.lift_off = true;
            } else {
                self.stop = 0;
                out.finished = true;
            }
            return out;
        }

        // 1. L'horloge : 10 images par phase, au prorata des pas écoulés.
        out.clock = self.clock();

        // 2. La visée (élan et ruée).
        if self.phase < 2 {
            self.aim(view.toward_foe, params.max_turn);
        }

        // 3. La touche (ruée seulement, sauf bit 3 des drapeaux).
        if self.phase == STRIKING_PHASE && params.flags & NO_STRIKE == 0 {
            let ours = params.sphere(view.center, self.heading);
            let gap = (ours.center - view.foe_sphere.center).length();
            let reach = ours.radius.raw().wrapping_add(view.foe_sphere.radius.raw());
            if !self.struck && !view.foe_guarded && gap.raw() < reach && view.sees_foe {
                self.deposit(params, mail);
                self.struck = true;
                self.stop = 1;
                out.struck = true;
            }
            // La trace de la ruée : un pas sur deux.
            out.trail = self.left & 1 != 0;
        }

        // 4. La vitesse : nulle pendant l'arrêt, sinon la direction inclinée de l'angle de la
        //    phase (cos à plat, sin en hauteur), fois la vitesse de la phase.
        if self.stop == 0 {
            let angle = params.phase_angle[self.phase as usize];
            let mut v = self.heading.normalize_or_up().scale(angle.cos());
            v.y = angle.sin();
            out.velocity = Some(v.scale(params.phase_speed[self.phase as usize]));
            out.lift_off = true;
        } else {
            out.velocity = Some(Vec3::ZERO);
            self.stop -= 1;
        }
        self.left -= 1;
        out
    }

    /// Corrige la direction vers l'adversaire, d'au plus `max_turn` (`0x020F7834..0x020F7904`)
    /// `[CRA]` code lu ; ≈ 1° par pas relevé dans le film `charge_cote`.
    ///
    /// Image : si l'écart est petit, on vise droit dessus ; sinon on tourne d'un cran fixe
    /// autour de l'axe perpendiculaire aux deux directions (leur produit vectoriel), et
    /// seulement si l'adversaire est devant (produit scalaire > 0).
    fn aim(&mut self, toward_foe: Vec3, max_turn: u16) {
        let mut target = toward_foe;
        target.y = Fx32::ZERO;
        if !target.is_nonzero() {
            target = self.heading;
        }
        if angle_between(target, self.heading).raw() <= max_turn {
            self.heading = target;
            return;
        }
        let axis = target.cross(self.heading);
        if !axis.is_nonzero() || target.dot(self.heading).raw() <= 0 {
            return;
        }
        // Tourner de −max_turn autour de `cible × direction` rapproche la direction de la
        // cible. Un vecteur parallèle à l'axe laisse la sortie intacte (`None`).
        let turned = self
            .heading
            .rotate_axis(axis, Angle::from_raw(max_turn.wrapping_neg()))
            .unwrap_or(self.heading);
        self.heading = turned.normalize_or_up();
    }

    /// Le coup glissé dans la boîte aux lettres (`0x020F79A8..0x020F7A40`), **sans**
    /// `AddHit` `[CRA][CONFIRMÉ EXP-031]` (relevé 2, lignes `M`) : genre 5, compteur + 1,
    /// dégâts ajoutés, `+0x1A` = −1 (remplacé, pas cumulé), projection, 100, et la direction
    /// à plat de la ruée. Les autres champs gardent le coup d'avant.
    fn deposit(&self, params: &ChargeParams, mail: &mut Mailbox) {
        mail.kind = CHARGE_KIND;
        mail.count = mail.count.wrapping_add(1);
        mail.damage = mail.damage.wrapping_add(params.damage);
        mail.hit_1a = -1;
        mail.hit_28 = params.knock_speed;
        mail.hit_2c = params.knock_angle;
        mail.hit_2e = MAIL_2E;
        mail.direction = Vec3::new(self.heading.x, Fx32::ZERO, self.heading.z).normalize_or_up();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les réglages de `SP_07` (fiche relue, `rom_body.rs`), dégâts effectifs 161.
    fn sp07() -> ChargeParams {
        ChargeParams {
            flags: 2,
            frozen_phases: 0,
            alt_animation: 0,
            damage: 161,
            knock_speed: 9830,
            knock_angle: 3641,
            max_turn: 182,
            phase_speed: [6554, 23757, 1638].map(Fx32::from_raw),
            phase_steps: [1, 7, 13],
            phase_angle: [0, 61895, 61895].map(Angle::from_raw),
            sphere_radius: Fx32::from_raw(20480),
            sphere_forward: Fx32::ZERO,
            sphere_lift: Fx32::from_raw(18432),
        }
    }

    fn at(x: f64, y: f64, z: f64) -> Vec3 {
        let r = |v: f64| Fx32::from_raw((v * 4096.0) as i32);
        Vec3::new(r(x), r(y), r(z))
    }

    /// L'adversaire loin devant : aucune touche possible.
    fn far_view() -> ChargeView {
        ChargeView {
            toward_foe: Vec3::new(Fx32::ONE, Fx32::ZERO, Fx32::ZERO),
            center: at(-70.0, 3.0, 15.0),
            foe_sphere: Sphere {
                center: at(10.0, 3.0, 15.0),
                radius: Fx32::from_raw(15155),
            },
            sees_foe: true,
            foe_guarded: false,
        }
    }

    /// Le film `charge_loin` (EXP-031, relevé 2) : vitesses x 6 554, 22 319, 1 539 ; le pas
    /// qui change de phase garde la vitesse ; horloge 40 960 puis 46 811 ; 1 + 7 + 13 pas, puis
    /// la fin.
    #[test]
    fn the_three_phases_of_the_far_film() {
        let params = sp07();
        let mut charge = Charge::start(at(-70.0, 0.1, 15.0), at(10.0, 0.1, 15.0), &params);
        assert_eq!(charge.heading, Vec3::new(Fx32::ONE, Fx32::ZERO, Fx32::ZERO));
        let mut mail = Mailbox::default();
        let view = far_view();
        let mut speeds = Vec::new();
        let mut clocks = Vec::new();
        let mut steps = 0;
        loop {
            let out = charge.step(&view, &params, &mut mail);
            steps += 1;
            if out.finished {
                break;
            }
            speeds.push(out.velocity.map(|v| v.x.raw()));
            clocks.push(out.clock);
        }
        // Pas 1 : élan ; pas 2 : changement de phase (vitesse gardée) ; 7 pas de ruée ;
        // changement ; 13 pas de fin ; changement → fin.
        assert_eq!(steps, 1 + 1 + 7 + 1 + 13 + 1);
        assert_eq!(speeds[0], Some(6554));
        assert_eq!(speeds[1], None);
        assert_eq!(speeds[2], Some(22319));
        assert_eq!(speeds[8], Some(22319));
        assert_eq!(speeds[9], None);
        assert_eq!(speeds[10], Some(1539));
        assert_eq!(clocks[2], Some(40960));
        assert_eq!(clocks[3], Some(46811));
        assert_eq!(clocks[4], Some(52663));
        assert_eq!(mail, Mailbox::default());
    }

    /// La trace de la ruée (EXP-046, scène `charge_loin`) : `SP_07` ruée de 7 pas, traces
    /// quand il reste 7, 5, 3 puis 1 pas (4 `GUN_KABE_HIT`), jamais pendant l'élan ni la fin.
    #[test]
    fn the_rush_leaves_a_trail_every_other_step() {
        let params = sp07();
        let mut charge = Charge::start(at(-70.0, 0.1, 15.0), at(70.0, 0.1, 15.0), &params);
        let mut mail = Mailbox::default();
        let view = far_view();
        let mut trail = Vec::new();
        for _ in 0..30 {
            let (phase, left) = (charge.phase, charge.left);
            let out = charge.step(&view, &params, &mut mail);
            if out.trail {
                trail.push((phase, left));
            }
            if out.finished {
                break;
            }
        }
        assert_eq!(trail, [(1, 7), (1, 5), (1, 3), (1, 1)]);
    }

    /// Le film `charge` : la touche au 7ᵉ pas de la ruée dépose le coup relevé (lignes `M`) ;
    /// la vitesse est nulle dès ce pas ; une seule touche.
    #[test]
    fn the_strike_fills_the_mailbox_once() {
        let params = sp07();
        let mut charge = Charge::start(at(-70.0, 0.1, 15.0), at(-30.0, 0.1, 15.0), &params);
        let mut mail = Mailbox {
            open: 1,
            ..Mailbox::default()
        };
        let mut view = far_view();
        // Notre boule (rayon 5,0) et la sienne (≈ 3,7) se touchent à moins de 8,7.
        view.foe_sphere.center = at(-30.0, 7.5, 15.0);
        let mut x = -70.0;
        let mut struck_at = None;
        for step in 0..30 {
            view.center = at(x, 3.0, 15.0);
            let out = charge.step(&view, &params, &mut mail);
            if out.struck {
                assert_eq!(struck_at, None, "une seule touche");
                struck_at = Some(step);
                assert_eq!(out.velocity, Some(Vec3::ZERO));
            }
            if let Some(v) = out.velocity {
                x += v.x.to_f64();
            }
            if out.finished {
                break;
            }
        }
        assert!(struck_at.is_some());
        assert_eq!(mail.kind, CHARGE_KIND);
        assert_eq!(mail.count, 1);
        assert_eq!(mail.damage, 161);
        assert_eq!(mail.hit_1a, -1);
        assert_eq!((mail.hit_28, mail.hit_2c, mail.hit_2e), (9830, 3641, 100));
        assert_eq!(mail.direction, Vec3::new(Fx32::ONE, Fx32::ZERO, Fx32::ZERO));
    }

    /// Bit 3 des drapeaux, adversaire protégé ou caché : pas de touche.
    #[test]
    fn no_strike_when_forbidden() {
        let close = |change: &dyn Fn(&mut ChargeParams, &mut ChargeView)| {
            let mut params = sp07();
            let mut view = far_view();
            view.foe_sphere.center = view.center;
            change(&mut params, &mut view);
            let mut charge = Charge::start(
                Vec3::ZERO,
                Vec3::new(Fx32::ONE, Fx32::ZERO, Fx32::ZERO),
                &params,
            );
            charge.phase = 1;
            charge.left = 3;
            charge.duration = 7;
            let mut mail = Mailbox::default();
            charge.step(&view, &params, &mut mail).struck
        };
        assert!(close(&|_, _| {}));
        assert!(!close(&|p, _| p.flags |= NO_STRIKE));
        assert!(!close(&|_, v| v.foe_guarded = true));
        assert!(!close(&|_, v| v.sees_foe = false));
    }

    /// La visée tourne d'au plus `max_turn` par pas vers l'adversaire, et pas en phase 2 ; un
    /// adversaire derrière (produit scalaire ≤ 0) ne la fait pas tourner.
    #[test]
    fn aim_turns_by_at_most_max_turn() {
        let params = sp07();
        let mut charge = Charge::start(
            Vec3::ZERO,
            Vec3::new(Fx32::ONE, Fx32::ZERO, Fx32::ZERO),
            &params,
        );
        let side = Vec3::new(Fx32::ONE, Fx32::ZERO, Fx32::ONE).normalize_or_up();
        charge.aim(side, params.max_turn);
        // −182 crans : la table ignore les 4 bits du bas (case de −192 crans) : sin = −75,
        // cos = 4 095 ; la direction tourne de ≈ 1,05° vers +z. (Mesurer l'angle par `acos`
        // ou `atan2` serait trop grossier si près de 0° : on compare le vecteur exact.)
        assert_eq!(charge.heading.raw(), [4095, 0, 75]);
        // Petit écart : on vise droit dessus.
        charge.aim(charge.heading, params.max_turn);
        // Derrière : rien ne bouge.
        let before = charge.heading;
        charge.aim(
            Vec3::new(-Fx32::ONE, Fx32::ZERO, Fx32::ZERO),
            params.max_turn,
        );
        assert_eq!(charge.heading, before);
    }
}
