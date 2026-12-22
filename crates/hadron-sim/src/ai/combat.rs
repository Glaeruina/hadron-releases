//! Le cerveau au combat (Phase 10, sous-étape 10.4, palier 5) : le cas 3 d'`AiBrainThinkStep`
//! (`0x021091BC`), des mesures aux boutons.
//!
//! Image : une liste de questions posées toujours dans le même ordre (« faut-il esquiver ?
//! sauter ? tirer ? »). Chaque question peut lancer un dé dans le générateur commun : l'ordre
//! compte, une question écrite trop tôt décalerait les dés de toutes les suivantes. Elles sont
//! donc écrites dans l'ordre du jeu, une à une (palier 5a : le cadre et la fin du tour).
//!
//! En vrai, [`Brain::fight`] : les mesures ([`Senses`]), la remise à zéro d'une manœuvre à la
//! fin d'une reprise, les délais plafonnés quand la classe de l'autre change
//! ([`Combat::clamp_delays`]), la manœuvre 1 annulée quand la situation de Fusion change, les
//! balles vers lui, les menaces ([`Threats`]), puis les boutons : à terre, A au hasard ; sinon la
//! croix voulue et le toucher `[CRA][code lu]`.

use hadron_fx::{Fx32, Vec3};

use super::charge::ChargeForecast;
use super::maneuvers::{Dodges, Evade, Move};
use super::navigation::Route;
use super::senses::{Body, Other, Senses};
use super::threats::{Arms, Here, Threats};
use super::waypoints::{Survey, Waypoints};
use super::{Brain, Profile, percent};
use crate::collision::CollisionWorld;
use crate::gun::Shooter;
use crate::walk::{AirdashKind, Mover, MoverParams, SHOW_IDLE};
use crate::{Buttons, Rand};

/// X (`0x400`) : l'attaque chargée l'emporte sur tout le reste, toucher compris (`0x0210955C`).
const X: u16 = 0x400;

/// Ce que le cerveau regarde au début d'un tour de combat.
pub struct Fighting<'a> {
    /// Le Robo qui pense.
    pub me: Body<'a>,
    /// L'autre Robo.
    pub other: Other<'a>,
    pub world: &'a CollisionWorld,
    /// Le Robo qui pense, pour les examens des menaces.
    pub here: Here,
    /// Les armes des deux Robos (les siennes d'abord).
    pub arms: [Arms<'a>; 2],
    /// Le pistolet de l'autre, dont il prédit les balles vers lui (`+0x5F0`).
    pub other_gun: Shooter<'a>,
    /// Sa sphère de touche (`body + 0x23C`).
    pub hit_radius: Fx32,
    /// Celle de l'autre, que son tir viserait.
    pub other_radius: Fx32,
    /// Son pistolet, dont il prédit les touches (`AiPredictGunHitSteps` depuis un autre bout de
    /// canon) ; `None` : il n'en a pas.
    pub gun: Option<Shooter<'a>>,
    /// Ses pas d'invulnérabilité restants (`s8 S + 9`).
    pub guard: i8,
    /// Sa jauge de Fusion est prête (`SoulReady` : pleine et au repos).
    pub soul_ready: bool,
    /// Ses PV et ceux de l'autre (`S + 0x34`) ; leur maximum est [`crate::hit::START_HP`] pour
    /// les deux (`S + 0x30`, 1 000 dans les relevés).
    pub hp: [i32; 2],
    /// Les secondes de combat que voit le cerveau : `|limite − minuterie / 30|`, calculé par
    /// `CombatMain` à l'image d'avant (0 au premier tour) ; voir `Training::elapsed_seconds`.
    pub elapsed: i32,
    /// Ses réglages de mouvement tels que sa saleté les a laissés (vitesse maximale
    /// `S + 0x39F8`, saut `S + 0x3A08`, rayon de sa bulle, airdash).
    pub mover_params: &'a MoverParams,
    /// La prédiction de l'attaque chargée de l'**autre** contre lui (le cerveau de l'autre,
    /// `+0x614` à `+0x63C`).
    pub other_charge: ChargeForecast,
    /// La prédiction de **son** attaque chargée contre l'autre (son cerveau, `+0x614`), faite au
    /// début du tour pour les deux cerveaux.
    pub charge: ChargeForecast,
    /// Son relevé des repères de ce tour (le plus proche, l'évasion, les balles, les notes…).
    pub survey: &'a Survey,
    /// Celui de l'autre cerveau, fait juste avant (la distance de l'autre Robo à chaque repère).
    pub other_survey: &'a Survey,
    /// Les repères de l'arène et leurs liaisons libres.
    pub waypoints: &'a Waypoints,
    /// Le centre de sa bulle (`GetBubble` avec `S + 1` : en l'air, monté de la hauteur de son
    /// bassin × `body + 0x232`), d'où part le rayon vers un repère.
    pub bubble_center: Vec3,
    /// La hauteur du bas de sa bulle au-dessus de ses pieds (`RoboBubbleBottomHeight`).
    pub bubble_bottom: Fx32,
    /// La boîte aux lettres de l'autre était fermée à son dernier pas (`S + 0x2A`, bit `0x400`).
    pub other_closed: bool,
}

/// Les délais des armes (`AiBrain + 0x54`, `+ 0x60`, `+ 0x64`, `+ 0x68`) : posés par leurs
/// décisions (palier 5f), plafonnés par [`Combat::clamp_delays`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delays {
    pub charge: i32,
    pub gun: i32,
    pub bomb: i32,
    pub pod: i32,
}

/// La part du cerveau qui sert au combat, gardée d'un tour à l'autre (`AiBrainsCreate` : tout à
/// 0, sauf les balles à −1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combat {
    pub senses: Senses,
    pub threats: Threats,
    /// `+0x5F0` : pas avant qu'une balle de l'autre déjà en vol le touche (−1 : aucune, −2 :
    /// pas de balle).
    pub bullet_hit_steps: i32,
    /// `+0x6C` : les pas avant la prochaine réaction aux balles (`react_to_bullets`).
    pub bullet_react_wait: i32,
    pub delays: Delays,
    /// `+0x5A8` : la manœuvre en cours (0 : aucune, 1 à 6).
    pub maneuver: i32,
    /// `+0x5AC` : ses pas restants (décomptés par la navigation).
    pub maneuver_left: i32,
    /// `+0x5E8` : une balle à esquiver (posé par la réaction aux balles, relu par le saut).
    pub bullet_dodge: bool,
    /// `+0x5BC` : la croix voulue, ajoutée aux boutons à la fin du tour.
    pub wish_dpad: u16,
    /// `+0x6BC` : le toucher du tour d'avant.
    pub last_touch: bool,
    /// `+0x6EC` : les boutons que les décisions de ce tour appuient (vidés au début du tour).
    pub buttons: u16,
    /// `+0x5C0` : les pas où A reste tenu.
    pub a_hold: i32,
    /// `+0x58`, `+0x5C` : les pas avant le prochain saut au hasard, avant le prochain second
    /// appui en l'air (`AiJumpButtonStep`).
    pub jump_wait: i32,
    pub air_press_wait: i32,
    /// `+0x604` : les pas où L reste tenu pour charger le pod (`AiDecidePodThrow`).
    pub pod_hold: i32,
    /// `+0x5F4` : les pas où R reste tenu pour charger la bombe (`AiDecideBombThrow`).
    pub bomb_hold: i32,
    /// `+0x30` : en combien de pas toucherait la première salve d'un tir qui partirait
    /// maintenant, le Robo continuant sa course (0 : aucune).
    pub shot_hit_steps: i32,
    /// La manœuvre lancée (`+0x5C4` à `+0x5EC`).
    pub moving: Move,
    /// L'esquive de l'attaque chargée (`+0x6A4` à `+0x6B8`).
    pub evade: Evade,
    /// Les cinq directions d'esquive sondées (`+0x640` à `+0x6A0`).
    pub dodges: Dodges,
    /// La route de repère en repère (`+0x418` à `+0x5B8`).
    pub route: Route,
}

impl Default for Combat {
    fn default() -> Self {
        Self {
            senses: Senses::default(),
            threats: Threats::default(),
            bullet_hit_steps: -1,
            bullet_react_wait: 0,
            delays: Delays::default(),
            maneuver: 0,
            maneuver_left: 0,
            bullet_dodge: false,
            wish_dpad: 0,
            last_touch: false,
            buttons: 0,
            a_hold: 0,
            jump_wait: 0,
            air_press_wait: 0,
            pod_hold: 0,
            bomb_hold: 0,
            shot_hit_steps: 0,
            moving: Move::default(),
            evade: Evade::default(),
            dodges: Dodges::default(),
            route: Route::default(),
        }
    }
}

impl Brain {
    /// Un tour de combat (`AiBrainThinkStep`, cas 3) : les boutons de sa manette virtuelle et
    /// son toucher de l'écran.
    pub fn fight(&mut self, view: Fighting, rand: &mut Rand) -> (Buttons, bool) {
        let me = view.me.mover;
        let c = &mut self.combat;
        c.wish_dpad = 0;
        c.buttons = 0;
        let soul_before = c.senses.soul_situation;
        let changed = c.senses.sense(view.me, view.other, view.world);
        // Au dernier pas d'une reprise au sol, la manœuvre est oubliée (`0x021092F8`) ; le jeu
        // y écrit aussi −1 en `+0x5A0`, que rien ne relit.
        if me.walker.flag != 2 && me.countdown() == 1 {
            c.maneuver = 0;
            c.maneuver_left = 0;
            c.bullet_dodge = false;
        }
        if changed {
            c.clamp_delays(&self.profile, me);
        }
        // La manœuvre 1 ne survit pas à un changement de la situation de Fusion.
        if c.maneuver == 1 && c.senses.soul_situation != soul_before {
            c.maneuver = 0;
            c.maneuver_left = 0;
        }
        // Les balles en vol vers lui ne sont prédites qu'après les manœuvres ; celles-ci lisent
        // donc la prédiction du tour d'avant.
        c.maneuvers(&self.profile, &view, self.last_pad, rand);
        c.bullet_hit_steps = view.other_gun.bullet_steps(
            view.here.center,
            Vec3::ZERO,
            view.hit_radius,
            view.world,
            rand,
        );
        c.react_to_bullets(
            &self.profile,
            me,
            view.here.jump_pushes,
            self.last_pad,
            rand,
        );
        c.threats.scan(view.here, view.arms);
        c.navigate(&self.profile, &view, rand);
        c.jump(&self.profile, &view, self.last_pad, rand);
        c.steer(&self.profile, &view);
        c.decide_charge(&self.profile, &view, self.last_pad, rand);
        c.decide_pod(&self.profile, &view, self.last_pad, rand);
        c.decide_bomb(&self.profile, &view, self.last_pad, rand);
        c.decide_gun(&self.profile, &view, self.last_pad, rand);
        let (pad, touch) = if me.down_flag {
            // À terre : rien d'autre que A au hasard, s'il n'était pas déjà tenu.
            let a = !self.last_pad.contains(Buttons::A) && percent(rand, self.profile.die_chance());
            (if a { Buttons::A.bits() } else { 0 }, false)
        } else {
            let (pad, touch) = (
                c.buttons | c.wish_dpad,
                c.fusion_touch(&self.profile, &view),
            );
            if pad & X != 0 {
                (X, false)
            } else {
                (pad, touch)
            }
        };
        c.last_touch = touch;
        let pad = Buttons::from_bits(pad);
        self.last_pad = pad;
        (pad, touch)
    }
}

impl Combat {
    /// `AiClampActionDelays` (`0x02104B2C`) : les délais des armes ramenés sous les plafonds du
    /// profil (celui du pistolet selon « en l'air », déjà mis à jour ; tous mis à l'échelle sauf
    /// celui de l'attaque chargée), et les examens des menaces refaits tout de suite.
    pub fn clamp_delays(&mut self, profile: &Profile, me: &Mover) {
        let cap = |n: i32| self.scaled(n, Scale::Divide, profile, me);
        let gun = cap(profile.gun_delay_cap[usize::from(self.senses.airborne)]);
        let (bomb, pod) = (cap(profile.bomb_delay_cap), cap(profile.pod_delay_cap));
        let d = &mut self.delays;
        d.charge = d.charge.min(profile.charge_delay_cap);
        d.gun = d.gun.min(gun);
        d.bomb = d.bomb.min(bomb);
        d.pod = d.pod.min(pod);
        self.threats.bomb_cooldown = 0;
        self.threats.pod_cooldown = 0;
    }

    /// `AiReactToIncomingBullets` (`0x02104484`) : une balle de l'autre va le toucher
    /// (`+0x5F0`, prédite juste avant). Très bientôt (sous les poussées du saut) : X au hasard
    /// (`react_percent[1]`) ; dans la durée d'un saut : le saut d'esquive (manœuvre 2,
    /// `react_percent[0]`). Puis `threat_scan_steps` pas sans réagir, que le dé ait dit oui ou
    /// non `[CRA][code lu]`.
    pub fn react_to_bullets(
        &mut self,
        profile: &Profile,
        me: &Mover,
        jump_pushes: i32,
        last_pad: Buttons,
        rand: &mut Rand,
    ) {
        // Rien pendant une autre manœuvre que l'esquive de l'attaque chargée (3).
        if !matches!(self.maneuver, 0 | 1 | 3) {
            return;
        }
        let steps = self.bullet_hit_steps;
        // Plus aucune balle en vol (−2) : l'attente est oubliée.
        if steps == -2 {
            self.bullet_react_wait = 0;
        }
        // L'attente se décompte, et ce tour-là il ne réagit pas.
        if self.bullet_react_wait > 0 {
            self.bullet_react_wait -= 1;
            return;
        }
        // −1 : des balles volent, mais aucune ne le touchera.
        if steps < 0 {
            return;
        }
        if steps <= jump_pushes {
            // Trop tard pour sauter : X, si le tronc des commandes était libre et que X n'était
            // pas déjà tenu.
            if me.show_flags & SHOW_IDLE == 0 || last_pad.contains(Buttons::X) {
                return;
            }
            self.bullet_react_wait = profile.threat_scan_steps;
            if percent(rand, profile.react_percent[1]) {
                self.buttons |= X;
            }
            return;
        }
        // Plus loin que la durée d'un saut (`AiJumpStepsEstimate` : 2,5 poussées) : rien encore.
        if steps > (jump_pushes >> 1) + jump_pushes * 2 {
            return;
        }
        // Sauter : prêt à tirer (bit 1 des actions possibles) et A pas tenu au tour d'avant.
        if me.show_flags & 2 == 0 || last_pad.contains(Buttons::A) {
            return;
        }
        self.bullet_react_wait = profile.threat_scan_steps;
        if percent(rand, profile.react_percent[0]) {
            self.maneuver = 2;
            self.a_hold = jump_pushes * 3;
            self.bullet_dodge = true;
            self.moving.shot_after = profile.shot_after_dodge;
        }
    }
}

/// Les deux modes d'`AiScaleByProfilePercent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// Mode 0 (les chances) : `n × pourcentage / 100`.
    Multiply,
    /// Mode 1 (les délais) : `n × 100 / pourcentage`.
    Divide,
}

/// `AiScaleByProfilePercent` (`0x02104A34`) : le pourcentage (au moins 1) de l'élan de
/// transformation pendant celui-ci, celui du sol hors manœuvre quand des pas de manœuvre
/// restent ; sinon `n` tel quel. Divisions arrondies vers 0 (`Div32Signed`).
pub fn scale(
    n: i32,
    mode: Scale,
    maneuver: i32,
    maneuver_left: i32,
    profile: &Profile,
    transforming: bool,
) -> i32 {
    let percent = if transforming {
        profile.scale_percent[1]
    } else if maneuver == 0 && maneuver_left > 0 {
        profile.scale_percent[0]
    } else {
        return n;
    };
    let percent = i32::from(percent).max(1);
    match mode {
        Scale::Multiply => n.wrapping_mul(percent) / 100,
        Scale::Divide => n.wrapping_mul(100) / percent,
    }
}

impl Combat {
    /// [`scale`] avec la manœuvre en cours et l'élan de transformation du Robo qui pense.
    pub(super) fn scaled(&self, n: i32, mode: Scale, profile: &Profile, me: &Mover) -> i32 {
        let transforming = transform_dashing(me);
        scale(
            n,
            mode,
            self.maneuver,
            self.maneuver_left,
            profile,
            transforming,
        )
    }
}

/// `RoboIsTransformDashing` (`0x02104AFC`) : sous-état 7, préparation finie, élan pas fini.
pub(super) fn transform_dashing(me: &Mover) -> bool {
    me.airdash
        .is_some_and(|a| a.kind == AirdashKind::Transform && a.prep_left < 1 && a.dash_left != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_divides_by_the_percent_only_after_a_maneuver() {
        let profile = Profile {
            scale_percent: [50, 25],
            ..Profile::default()
        };
        let div = Scale::Divide;
        assert_eq!(
            scale(30, div, 0, 0, &profile, false),
            30,
            "pas de pas restants"
        );
        assert_eq!(
            scale(30, div, 2, 5, &profile, false),
            30,
            "manœuvre en cours"
        );
        assert_eq!(scale(30, div, 0, 5, &profile, false), 60, "30 × 100 / 50");
        assert_eq!(
            scale(30, div, 2, 0, &profile, true),
            120,
            "élan : 30 × 100 / 25"
        );
        assert_eq!(
            scale(30, Scale::Multiply, 0, 5, &profile, false),
            15,
            "30 × 50 / 100"
        );
    }
}
