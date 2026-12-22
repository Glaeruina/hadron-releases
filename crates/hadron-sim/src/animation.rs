//! Le chef d'orchestre des marionnettes : l'état d'animation du Robo (`S + 0x48`), son horloge
//! d'animation (`S + 0x5C`), son regard (`S + 0xF4`) et l'orientation de son modèle
//! (`S + 0x104`) (EXP-019, relevés 12 à 14). Référence : `docs/experiments/EXP-019-tir.md`.
//!
//! Image : la marionnette joue le morceau que le chef lui donne (l'animation de la case de la
//! table égale à l'état) au tempo qu'il bat (l'horloge, en images `fx32`). Le chef décide à
//! chaque pas, d'après ce que le Robo vient de faire : marcher, courir, sauter, atterrir,
//! tirer, faire un airdash ou rester planté là.
//!
//! Dans le jeu, ces décisions sont mêlées aux déplacements dans `UpdateRobo` (`0x020F5050`).
//! Ici, elles se lisent après coup, à partir du Robo **avant** et **après** son pas
//! ([`Mover`] est `Copy`) : la branche suivie se déduit de l'état d'avant, comme le jeu la
//! choisit à l'entrée.
//!
//! Les réactions aux coups reçus (EXP-022) : sursaut (17, 27, 29), DOWN (27 à 30), relevé (33).
//!
//! La visée de la bombe au sol (EXP-028) : états 8, 9 et 10.
//!
//! La visée de la bombe en l'air : état 22.
//!
//! Le geste du pod (EXP-030) : états 23 (au sol) et 24 (en l'air).
//!
//! La course « en esquive » (état 14) : en vue, en courant, pendant que l'adversaire tire
//! (EXP-062).
//!
//! Pas encore écrit : les états `0x26` à `0x2B`.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::gun::{Gun, GunParams};
use crate::react::{self, Reaction};
use crate::walk::{AirdashKind, Bombing, Mover, Podding};

/// Le point d'où `SP_07` regarde l'adversaire, par rapport à ses pieds (`S + 0x3A9C`, ajouté
/// par `0x020F42F8`) : (−1,81 ; 1,91 ; 0) (relevé 21 d'EXP-017). C'est la translation de repos
/// de son `jnt_kataR` ; pour un autre corps : `BodyRig::eye_offset` (EXP-025).
pub const EYE_OFFSET: Vec3 = Vec3::from_raw([-7406, 7839, 0]);

/// Un pas de pivot à l'arrêt : 15° (`0xAAA`), dans un sens ou dans l'autre (constantes
/// `0x020F6048` et `0x020F604C`).
const PIVOT: Angle = Angle::from_raw(0x0AAA);

/// Écart de regard (vu de dessus) au-delà duquel le Robo à l'arrêt pivote : 22,5°.
const PIVOT_THRESHOLD: u16 = 0x1000;

/// Les états utilisés (numéros du jeu = cases de la table des animations du corps).
pub mod state {
    pub const AIM_WALK: i32 = 0;
    pub const AIM_RUN: i32 = 1;
    pub const AIM_BACK_WALK: i32 = 2;
    pub const AIM_BACK_RUN: i32 = 3;
    /// La course en esquive (`0x020F5750`) : en vue, en courant, l'adversaire en sous-état 1
    /// (il tire) ; le jeu écrit 14 ou 15 selon le sens, puis 14 dans tous les cas
    /// `[CRA][CONFIRMÉ EXP-062]`.
    pub const DODGE_RUN: i32 = 14;
    pub const AIM_JUMP: i32 = 4;
    pub const WPN_STANCE: i32 = 5;
    pub const WPN_R90: i32 = 6;
    pub const WPN_L90: i32 = 7;
    /// La visée de la bombe (sous-état 2, `0x020F6874`), puis ses deux pivots (`0x020F6890`,
    /// `0x020F68B4`) `[CRA]` code lu.
    pub const BOMB_STANCE: i32 = 8;
    pub const BOMB_L90: i32 = 9;
    pub const BOMB_R90: i32 = 10;
    /// La visée de la bombe en l'air (`0x020F6970`) `[CRA][CONFIRMÉ EXP-028]`.
    pub const BOMB_JUMP: i32 = 22;
    /// Le geste du pod, au sol et en l'air (`0x020F6A58`, `0x020F6A74`)
    /// `[CRA][CONFIRMÉ EXP-030]`.
    pub const POD_STANCE: i32 = 23;
    pub const POD_JUMP: i32 = 24;
    pub const STANCE: i32 = 11;
    pub const WALK: i32 = 12;
    pub const RUN: i32 = 13;
    pub const JUMP: i32 = 16;
    pub const LANDING: i32 = 17;
    pub const LANDING_LONG: i32 = 18;
    pub const WPN_STIFF: i32 = 19;
    pub const WPN_JUMP: i32 = 20;
    pub const WPN_JUMP_STIFF: i32 = 21;
    /// La préparation du double saut d'un corps de type 1 (`0x020F6C40`).
    pub const DOUBLE_JUMP: i32 = 25;
    pub const AIRDASH: i32 = 26;
    /// La transformation (`TRF_*_F`) : préparation du sous-état 7.
    pub const TRANSFORM: i32 = 35;
    /// Le retour de transformation (`TRF_*_E`).
    pub const TRANSFORM_END: i32 = 36;
    /// Projeté (DOWN) ou sursaut en l'air, coup reçu de face.
    pub const HIT_FRONT: i32 = 27;
    /// DOWN arrêté par un mur, puis couché, coup reçu de face.
    pub const HIT_FRONT_STOPPED: i32 = 28;
    /// Comme [`HIT_FRONT`], coup reçu de dos.
    pub const HIT_BACK: i32 = 29;
    /// Comme [`HIT_FRONT_STOPPED`], coup reçu de dos.
    pub const HIT_BACK_STOPPED: i32 = 30;
    /// Le relevé.
    pub const GET_UP: i32 = 33;
    /// Le DOWN de lave (`S + 4` = 11, `0x020F8114`) `[CRA][CONFIRMÉ EXP-036]` (relevé 16).
    pub const LAVA: i32 = 31;
}

/// L'état d'animation d'un Robo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animator {
    /// L'état (`S + 0x48`) : la case de la table des animations jouée.
    pub state: i32,
    /// L'horloge d'animation (`S + 0x5C`), en images `fx32`.
    pub clock: i32,
    /// La case dont l'animation est en place (`S + 0x54`) : un changement remet l'image à 0.
    pub playing: i32,
    /// Le regard (`S + 0xF4`).
    pub look: Vec3,
    /// Le compteur de virage à l'arrêt (`s8 S + 0xA`).
    pub turn: i8,
    /// L'orientation du modèle (`S + 0x104`), 9 `fx32` dans l'ordre de la DS.
    pub rotation: [i32; 9],
    /// L'animation a changé à ce pas : son image posée est 0 (`0x020FA1F8`).
    pub restarted: bool,
    /// Pas un champ du jeu : l'horloge de la marche a passé la moitié de son cycle à ce pas,
    /// le son de pas part (case 8 du pupitre, `0x020F5808`, EXP-057).
    pub footstep: bool,
}

/// Ce que le chef d'orchestre doit savoir, en plus du Robo.
#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
    /// La ligne de vue vers l'adversaire, libre (`S + 0`), telle que ce pas l'a lue.
    pub sees: bool,
    /// La position de l'adversaire (`[S + 0x100]`).
    pub target: Vec3,
    /// La vitesse maximale au sol (`S + 0x39F8`) : la course commence à 0,8125 fois elle.
    pub max_speed: Fx32,
    /// Pas de préparation d'un airdash (`S + 0x22` à son départ).
    pub airdash_prep: i16,
    /// Le pistolet du Robo, s'il en a un.
    pub gun: Option<(&'a Gun, &'a GunParams)>,
    /// Le dernier coup venait de face (`s8 S + 7`, tel que la machine à états le lit, avant
    /// l'ouverture de la boîte) : il choisit l'animation des réactions.
    pub from_front: bool,
    /// La secousse du martelage (`S + 0x60`) au début du pas, avant la machine à états
    /// (`hadron_sim::react::Health::shake`) : elle décale l'horloge du palier couché.
    pub shake: i32,
    /// Le regard imposé par la boîte aux lettres à ce pas (départ ou relance d'un DOWN :
    /// `hadron_sim::walk::Fought::facing`) ; elle passe après la machine à états.
    pub facing: Option<Vec3>,
    /// Le point des yeux (`S + 0x3A9C`, `BodyRig::eye_offset`) : [`EYE_OFFSET`] pour `SP_07`.
    pub eye: Vec3,
    /// Ce que la visée de la bombe regarde, quand le Robo en a une.
    pub bomb: Option<BombSight>,
    /// La direction du pod lancé à ce pas (`hadron_sim::walk::PodOrder::Launch`) : le Robo
    /// la regarde (EXP-030).
    pub pod_launch: Option<Vec3>,
    /// L'étendue de l'horloge du DOWN de lave (`cmn001 + 0x3C` : 30), lue par `0x020F80EC`.
    pub lava_span: i16,
    /// L'adversaire tire (`[S + 0x3AC8] + 4` = 1, son `Mover::shooting`), tel qu'il est au
    /// moment de notre pas : la course devient la course en esquive.
    pub other_shooting: bool,
}

/// Ce que lit la visée de la bombe côté Robo (`0x020F66C0`–`0x020F6818`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombSight {
    /// Le curseur, après l'appel de la bombe de ce pas (`bombe + 0x30`, `0x020EA8A4`).
    pub cursor: Vec3,
    /// Notre centre (`[objet + 4]`, celui du pas précédent : `UpdateRobo` le rafraîchit
    /// après la machine à états) `[CRA][vérifiée : la bombe rejouée identique au jeu sur 190 pas, `pickup_film.rs`, EXP-028]`.
    pub own_center: Vec3,
    /// Le centre de l'adversaire (`[S + 0x3AC8] + 0x308`), idem.
    pub foe_center: Vec3,
    /// Le dernier obus de la salve est parti à ce pas (`Bomb::call` rend vrai).
    pub thrown: bool,
}

/// L'état d'animation d'un airdash, selon sa variante.
fn airdash_state(kind: AirdashKind) -> i32 {
    match kind {
        AirdashKind::Dash | AirdashKind::Transform => state::AIRDASH,
        AirdashKind::DoubleJump => state::DOUBLE_JUMP,
    }
}

/// `arrondi(a × f)` (`smull` + `0x800`, `0x020F55E4`…).
fn mul(a: Fx32, f: i32) -> i32 {
    a.mul_round(Fx32::from_raw(f)).raw()
}

/// `FX_Div((total − restant) << 12, total << 12)` : l'avancement d'un décompte, de 0 à 1.
fn progress(total: i16, left: i16) -> Fx32 {
    Fx32::from_int(i32::from(total) - i32::from(left)).div(Fx32::from_int(i32::from(total)))
}

/// `FX_Div(((total − restant) × 10) << 12, total << 12)` : l'avancement sur 10 images, divisé
/// d'un coup (sursaut et relevé, `0x020F7CDC`, `0x020F81E8`) ; 0 si `total` ≤ 0.
fn progress_ten(total: i16, left: i16) -> i32 {
    progress_over(total, left, 10)
}

/// `FX_Div(((total − restant) × span) << 12, total << 12)` : l'avancement sur `span` images ;
/// 0 si `total` ≤ 0.
fn progress_over(total: i16, left: i16, span: i16) -> i32 {
    if total <= 0 {
        return 0;
    }
    let done = (i32::from(total) - i32::from(left)) * i32::from(span);
    Fx32::from_int(done)
        .div(Fx32::from_int(i32::from(total)))
        .raw()
}

/// La rotation Y du modèle tirée d'un regard (`0x020F979C`–`0x020F97CC`) : `FX_Atan2(x, z)`,
/// la table sinus, puis `MTX_RotY33` : [cos, 0, −sin ; 0, 1, 0 ; sin, 0, cos].
pub fn rotation_of(look: Vec3) -> [i32; 9] {
    let a = Angle::atan2(look.x, look.z);
    let (s, c) = (a.sin().raw(), a.cos().raw());
    [c, 0, -s, 0, 4096, 0, s, 0, c]
}

impl Animator {
    /// Au départ du combat : la garde, regard `look`.
    pub fn new(look: Vec3) -> Animator {
        Animator {
            state: state::STANCE,
            clock: 0,
            playing: state::STANCE,
            look,
            turn: 0,
            rotation: rotation_of(look),
            restarted: false,
            footstep: false,
        }
    }

    /// L'image de l'animation à poser ce pas (`fx32`), pour une animation de `frames`
    /// images : 0 au premier pas d'une nouvelle animation, sinon l'horloge modulo la longueur
    /// (`0x020FA1B4`, puis `0x020FA1F8`).
    pub fn frame(&self, frames: u16) -> i32 {
        if self.restarted {
            return 0;
        }
        // Le reste de `Div32Signed` (`0x02093D10`, arrondie vers zéro) : du signe de
        // l'horloge, comme `%` en Rust.
        let length = i32::from(frames.max(1)) << 12;
        self.clock.wrapping_rem(length)
    }

    /// Un pas : `before` et `after` = le Robo à l'entrée et à la sortie de son pas.
    /// Le regard que la boîte aux lettres lit pendant le pas (`sp + 0x13C` d'`UpdateRobo` : la
    /// machine à états l'a déjà posé, la boîte est ouverte après elle) : vers l'adversaire
    /// pendant un tir, ou en l'air s'il est en vue ; sinon le regard d'avant le pas. Rend aussi
    /// le regard vers l'adversaire si le Robo, au sol et en vue, marche à ce pas (`moving` : la
    /// marche du pas est connue à l'ouverture de la boîte) `[CRA][code lu ; CONFIRMÉ EXP-070 :
    /// combat gagné, tour 400]`.
    /// Un coup reçu pendant un pivot à l'arrêt, la visée d'une bombe ou un pod : le regard d'avant
    /// le pas `[CRA][CONFIRMÉ EXP-070 : film des coups reçus, tours 1510, 1893, 2217, 3340,
    /// 3412]`.
    pub fn look_before_mail(
        &self,
        before: &Mover,
        target: Vec3,
        sees: bool,
    ) -> (Vec3, Option<Vec3>) {
        let p = before.walker.position;
        let to_enemy = Vec3::new(target.x - p.x, Fx32::ZERO, target.z - p.z).normalize_or_up();
        let busy = before.reaction.is_some()
            || before.bombing.is_some()
            || before.pausing.is_some()
            || before.podding.is_some()
            || before.charging.is_some();
        if busy {
            (self.look, None)
        } else if before.shooting.is_some() {
            (to_enemy, None)
        } else if before.airdash.is_some() {
            (self.look, None)
        } else if before.walker.flag == 2 {
            (if sees { to_enemy } else { self.look }, None)
        } else if sees && !before.vertical.recovering {
            (self.look, Some(to_enemy))
        } else {
            (self.look, None)
        }
    }

    pub fn step(&mut self, before: &Mover, after: &Mover, ctx: &Context) {
        // Au début de chaque pas : la garde (`0x020F50DC`) ; le regard voulu part du regard
        // actuel (`sp + 0x13C`, `0x020F510C`).
        self.state = state::STANCE;
        self.footstep = false;
        let mut look = self.look;
        // Vers l'adversaire, à plat, depuis nos pieds (`sp + 0x178`, `0x020F511C`) ; un
        // vecteur nul décale le Robo d'un trait en x, cas jamais relevé `[INCONNU]` ici.
        let p = before.walker.position;
        let to_enemy =
            Vec3::new(ctx.target.x - p.x, Fx32::ZERO, ctx.target.z - p.z).normalize_or_up();

        if let Some(reaction) = before.reaction {
            self.reacting(reaction, before, after, ctx, &mut look);
        } else if let Some(bombing) = before.bombing {
            self.bombing(bombing, before, after, ctx, &mut look);
        } else if let Some(pausing) = before.pausing {
            // La pause après la salve d'une bombe de type 2 (`S + 4` = 3, EXP-037) : la garde
            // (posée au début du pas), ou l'état 25 pour un corps à `body + 0x1FA` = 2
            // (`0x020F69B8`) `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, image 12 306]` ;
            // l'horloge = l'avancement du décompte (après son pas) sur 10 images.
            if pausing.air_body {
                self.state = state::DOUBLE_JUMP;
            }
            let left = pausing.countdown - 1;
            self.clock = progress(pausing.total, left)
                .mul_round(Fx32::from_raw(0xA000))
                .raw();
        } else if let Some(podding) = before.podding {
            self.podding(podding, before, ctx, &mut look);
        } else if let Some(charge) = before.charging {
            // L'attaque chargée (`S + 4` = 8, `0x020F77CC`) `[CRA][CONFIRMÉ EXP-031]` : l'état
            // 32 (37 pour la variante) à chaque pas, l'horloge de la phase s'il reste des pas ;
            // au pas qui finit l'attaque, l'état 11 (la garde, déjà posée).
            if !charge.ends_now() {
                self.state = charge.animation;
            }
            if let Some(clock) = charge.clock() {
                self.clock = clock;
            }
            // Le regard suit la direction de la ruée (comme l'élan de l'airdash)
            // `[CRA][CONFIRMÉ EXP-031]` (film `charge` : (4 096, 0, 26) → (4 096, 0, 0)).
            look = after.charging.map_or(charge.heading, |c| c.heading);
        } else if before.shooting.is_some() {
            self.shooting(before, ctx);
            // Le regard suit l'adversaire pendant tout le tir, en vue ou non (relevé 14 : le
            // Robo qui glisse en tirant le garde en face) ; où le code le pose n'est pas relu
            // `[CRA][vérifiée : regards identiques au jeu sur 18 corps, `anim_film`, EXP-025]`.
            look = to_enemy;
        } else if let Some(airdash) = before.airdash {
            // L'airdash (`S + 4` = 6, `0x020F6D3C`) : préparation, puis élan à la dernière
            // image ; le regard suit l'orientation de l'élan (`S + 0xC4`).
            if airdash.kind == AirdashKind::Transform {
                // `0x020F6EE8`–`0x020F6F20`, `0x020F6F84`–`0x020F6FAC`, `0x020F774C` : horloge
                // `30 × avancement` en préparation (35) et au retour (36) ; élan : 26, 0x5000,
                // regard = orientation ; fin : rien d'écrit.
                if airdash.prep_left > 0 {
                    self.state = if airdash.dash_left != 0 {
                        state::TRANSFORM
                    } else {
                        state::TRANSFORM_END
                    };
                    self.clock = progress(ctx.airdash_prep, airdash.prep_left).raw() * 30;
                } else if airdash.dash_left > 0 {
                    self.state = state::AIRDASH;
                    self.clock = 0x5000;
                    look = after.orientation;
                }
            } else if airdash.prep_left > 0 {
                self.state = airdash_state(airdash.kind);
                self.clock = progress(ctx.airdash_prep, airdash.prep_left).raw() * 5;
            } else if airdash.dash_left > 0 {
                self.state = state::AIRDASH;
                self.clock = 0x5000;
                look = after.orientation;
            }
            // Élan épuisé (`0x020F6E80`) : fin de l'airdash, aucun état écrit (la garde,
            // posée au début du pas), horloge inchangée.
        } else if before.walker.flag == 2 {
            // En l'air (`S + 1` = 2, `0x020F5C34`) : vers l'adversaire s'il est en vue.
            if ctx.sees {
                look = to_enemy;
                self.state = state::AIM_JUMP;
            } else {
                self.state = state::JUMP;
            }
            // En l'air pendant une reprise (`0x020F5F3C`) : état 26, après le regard (EXP-025).
            if before.vertical.recovering && before.vertical.landing_lag > 0 {
                self.state = state::AIRDASH;
            }
            // Un airdash qui part dans ce pas : son état tout de suite, horloge inchangée
            // (`0x020F5DF0`, `0x020F5E24`) : 25 pour le double saut (type 1), 26 sinon ; même
            // si un coup accepté à ce pas l'a coupé (`Mover::cut`, EXP-062).
            if let Some(airdash) = after.airdash.or(after.cut.airdash) {
                self.state = airdash_state(airdash.kind);
            }
        } else {
            self.ground(before, after, ctx, to_enemy, &mut look);
        }

        // La visée de la bombe commence à ce pas (`0x020F627C`–`0x020F6280`) : après
        // l'animation du sol (choisie sur la vitesse d'avant l'arrêt), horloge et compteur de
        // pivot remis à 0 ; même si un coup accepté à ce pas l'a coupée (`Mover::cut`, EXP-062).
        if before.bombing.is_none() && (after.bombing.is_some() || after.cut.bombing) {
            self.clock = 0;
            self.turn = 0;
        }
        // Le geste du pod commence à ce pas (`0x020F60E8`, `0x020F6350`) : après l'animation
        // de la marche ou du saut, l'horloge repart de 0 (le compteur de pivot est gardé) ;
        // même si un coup accepté à ce pas l'a coupé (`Mover::cut`, EXP-062).
        if before.podding.is_none() && (after.podding.is_some() || after.cut.podding) {
            self.clock = 0;
        }
        // La boîte aux lettres, ouverte après la machine à états, peut tourner le Robo face au
        // coup (départ ou relance d'un DOWN, `0x020F86E4`, `0x020F8A34`).
        if let Some(facing) = ctx.facing {
            look = facing;
        }
        // Le regard et l'orientation du modèle (`0x020F9770`–`0x020F97CC`).
        if look.is_nonzero() {
            self.look = look;
            self.rotation = rotation_of(look);
        }
        // Le démarrage de l'animation de l'état, s'il a changé (`0x020FA1F8`).
        self.restarted = self.playing != self.state;
        self.playing = self.state;
    }

    /// Le geste du pod (`S + 4` = 4, `0x020F6A44`–`0x020F6BF4`) `[CRA][CONFIRMÉ EXP-030]`
    /// (films `pickup_pod`, `pickup_pod_air`) : minuteur fini, rien n'est écrit (la garde,
    /// posée au début du pas, horloge gardée) ; sinon l'état 23 (sol) ou 24 (air), l'horloge
    /// `5 × avancement` (avant le décompte), et, au pas du lancer, le regard sur sa direction.
    fn podding(&mut self, podding: Podding, before: &Mover, ctx: &Context, look: &mut Vec3) {
        if podding.countdown <= 0 {
            return;
        }
        self.state = if before.walker.flag == 2 {
            state::POD_JUMP
        } else {
            state::POD_STANCE
        };
        self.clock = progress(podding.total, podding.countdown).raw() * 5;
        if let Some(direction) = ctx.pod_launch {
            *look = direction;
        }
    }

    /// Au sol, hors tir et hors airdash.
    fn ground(
        &mut self,
        before: &Mover,
        after: &Mover,
        ctx: &Context,
        to_enemy: Vec3,
        look: &mut Vec3,
    ) {
        // Juste après un contact : l'horloge repart de 0 (`0x020F52E0`).
        if before.vertical.landed.is_some() {
            self.clock = 0;
        }
        // La reprise (`S + 0x24` > 0, `0x020F5B50`) : atterrissage court s'il reste des
        // airdashes, long sinon ; l'horloge suit son avancement, sur 10 images.
        // Le pas est bloqué par la reprise exactement quand elle est encore en cours après
        // lui (`Vertical::advance`) ; il restait alors `landing_lag + 1` pas à son entrée.
        // Un coup qui coupe la reprise à ce pas : l'animation lit la reprise d'avant la coupure
        // (`Mover::cut_recovery`, EXP-037).
        let recovery = after.cut_recovery.unwrap_or(after.vertical);
        if recovery.recovering {
            // Un tir parti à ce pas récrit `S + 0x24` et `S + 0x22` avec son délai
            // (`0x020F616C`–`0x020F6174`). La branche de la reprise (`0x020F5B78`–`0x020F5BDC`)
            // ne passe qu'avec une reprise en cours à l'entrée du pas, et lit alors ces deux
            // compteurs **avant** le tir `[CRA][CONFIRMÉ EXP-062]` (`cmd002`, image 5097 :
            // 2 et 1 à l'entrée, horloge ½ × 10 images). Une reprise née à ce pas (le Robo
            // vient de se poser, puis tire) a l'avancement nul des deux délais égaux
            // `[CRA][CONFIRMÉ EXP-046]` (`body_TF_01`, `body_FO_01` : horloge 0).
            let (total, left) = match (before.shooting, after.shooting) {
                (None, Some(_)) if before.vertical.recovering => {
                    (before.vertical.landing_total, before.vertical.landing_lag)
                }
                (None, Some(shot)) => (recovery.landing_total, shot.countdown),
                _ => (recovery.landing_total, recovery.landing_lag + 1),
            };
            self.state = if after.airdashes > 0 {
                state::LANDING
            } else {
                state::LANDING_LONG
            };
            self.clock = if total <= 0 {
                0
            } else {
                progress(total, left)
                    .mul_round(Fx32::from_raw(0xA000))
                    .raw()
            };
            return;
        }
        // Au pas où la visée de la bombe commence, l'animation a lu la vitesse d'avant l'arrêt.
        let speed = after.halted_speed.unwrap_or(after.walker.speed);
        if speed.raw() > 0 {
            self.moving(speed, after, ctx, to_enemy, look);
        } else {
            self.standing(before, ctx, look);
        }
    }

    /// En mouvement au sol (`0x020F54F0`–`0x020F57D8`).
    fn moving(
        &mut self,
        speed: Fx32,
        after: &Mover,
        ctx: &Context,
        to_enemy: Vec3,
        look: &mut Vec3,
    ) {
        let run = speed.raw() > mul(ctx.max_speed, 0xD00);
        let mut factor = if run { 0xC00 } else { 0x1C00 };
        if ctx.sees {
            // En vue : on regarde l'adversaire ; avancer ou reculer selon la marche.
            *look = to_enemy;
            let forward = to_enemy.dot(after.walker.direction).raw() > 0;
            self.state = match (run, forward) {
                (true, _) if ctx.other_shooting => {
                    factor = 0xA00;
                    state::DODGE_RUN
                }
                (false, true) => state::AIM_WALK,
                (false, false) => state::AIM_BACK_WALK,
                (true, true) => state::AIM_RUN,
                (true, false) => state::AIM_BACK_RUN,
            };
        } else {
            *look = after.walker.direction;
            self.state = if run { state::RUN } else { state::WALK };
        }
        self.turn = 0;
        let before = self.clock;
        self.clock = self.clock.wrapping_add(mul(speed, factor));
        // Le pas : la place dans le cycle de 12 images (reste de la division, signé comme
        // `Div32Signed`) passe au-delà de 6 images.
        let half = |clock: i32| clock % 0xC000;
        self.footstep = half(before) <= 0x6000 && half(self.clock) > 0x6000;
    }

    /// À l'arrêt (`0x020F581C`–`0x020F59A8`), repris de `hadron_client::animation`
    /// (`[CRA][CONFIRMÉ EXP-017]`, relevé 21).
    fn standing(&mut self, before: &Mover, ctx: &Context, look: &mut Vec3) {
        let position = before.walker.position;
        let to_enemy = (ctx.target - (position + ctx.eye)).normalize_or_up();
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let enemy_flat = flat(to_enemy).normalize_or_up();
        let look_flat = if flat(*look).is_nonzero() {
            flat(*look).normalize()
        } else {
            enemy_flat
        };
        let gap = Angle::acos(enemy_flat.dot(look_flat));
        if ctx.sees {
            self.state = state::WPN_STANCE;
        } else {
            self.turn = 0;
            self.state = state::STANCE;
            self.clock = self.clock.wrapping_add(0x1000);
        }
        match self.turn {
            0 => {
                if gap.raw() > PIVOT_THRESHOLD && ctx.sees {
                    let left = to_enemy.cross(*look).y.raw() > 0;
                    (self.turn, self.state) = if left {
                        (3, state::WPN_L90)
                    } else {
                        (-3, state::WPN_R90)
                    };
                }
            }
            t => {
                let (angle, next, pivot) = if t > 0 {
                    (Angle::ZERO - PIVOT, t - 1, state::WPN_L90)
                } else {
                    (PIVOT, t + 1, state::WPN_R90)
                };
                *look = look.rotate_y(angle).normalize_or_up();
                self.turn = next;
                self.state = pivot;
                // 15,0 / 3,0 = 5 images par pas de pivot (`FX_Div`, `0x020F5934`).
                self.clock = self
                    .clock
                    .wrapping_add(Fx32::from_int(15).div(Fx32::from_int(3)).raw());
            }
        }
    }

    /// Pendant une réaction (EXP-022) : la machine à états du jeu lit le décompte **d'avant**
    /// le pas, moins un (un coup reçu dans ce même pas ne compte qu'au pas suivant). Une
    /// réaction qui se termine ne pose aucun état (la garde du début de pas), horloge
    /// inchangée.
    fn reacting(
        &mut self,
        reaction: Reaction,
        before: &Mover,
        after: &Mover,
        ctx: &Context,
        look: &mut Vec3,
    ) {
        let airborne = before.walker.flag == 2;
        let pick = |front: i32, back: i32| if ctx.from_front { front } else { back };
        match reaction {
            // Le sursaut (`0x020F7C74`–`0x020F7CF4`).
            Reaction::Flinch(timer) => {
                let left = timer.left - 1;
                if left <= 0 {
                    return;
                }
                if airborne {
                    self.state = pick(state::HIT_FRONT, state::HIT_BACK);
                    self.clock = 0;
                } else {
                    self.state = state::LANDING;
                    self.clock = progress_ten(timer.total, left);
                }
            }
            // Le DOWN de lave (`0x020F8004`–`0x020F8124`) : état 31 ; en l'air, l'horloge =
            // `FX_Div(((total − restant) × cmn001[0x3C]) << 12, total << 12)`, au sol 0. Le
            // total n'est pas toujours `cmn001 + 0x3C` : un DOWN ordinaire prolongé par la lave
            // garde le sien (75) `[CRA][CONFIRMÉ EXP-036]` (relevé 23 : horloge 6,0 au 2ᵉ pas).
            // Fin du décompte : à 0 PV, l'état 31 reste posé ; sinon le relevé (aucun état).
            Reaction::Down(down) if down.long => {
                let left = down.timer.left - 1;
                let still_down = matches!(after.reaction, Some(Reaction::Down(down)) if down.long);
                if left <= 0 && !still_down {
                    return;
                }
                self.state = state::LAVA;
                self.clock = if airborne {
                    progress_over(down.timer.total, left, ctx.lava_span)
                } else {
                    0
                };
            }
            // Le DOWN (`0x020F7D58`–`0x020F7F28`).
            Reaction::Down(down) => {
                let left = down.timer.left - 1;
                if left <= 0 {
                    return;
                }
                let mut stopped = down.stopped;
                if before.wall.is_nonzero() && !stopped {
                    // L'arrêt net contre le mur : le regard se tourne vers le mur (sa normale,
                    // retournée si elle s'éloigne du regard, `0x020F7DA0`–`0x020F7DE8`).
                    stopped = true;
                    *look = if look.dot(before.wall) >= Fx32::ZERO {
                        before.wall
                    } else {
                        before.wall.scale(-Fx32::ONE)
                    };
                }
                self.state = if stopped {
                    pick(state::HIT_FRONT_STOPPED, state::HIT_BACK_STOPPED)
                } else {
                    pick(state::HIT_FRONT, state::HIT_BACK)
                };
                self.clock = if airborne {
                    if stopped { 0x1000 } else { 0 }
                } else {
                    // Couché : l'horloge suit le temps passé au sol, puis attend au palier
                    // (où le martelage peut marteler : la secousse s'y ajoute, `0x020F4238`),
                    // puis finit.
                    let lain = i32::from(down.timer.total) - i32::from(left);
                    let left = i32::from(left);
                    let (rise, last, hold) = if stopped {
                        (15, 40, 0x18000)
                    } else {
                        (14, 30, 0xE000)
                    };
                    if lain < rise {
                        lain << 12
                    } else if left < 15 {
                        (last - left) << 12
                    } else {
                        hold + react::shake_offset(ctx.shake)
                    }
                };
            }
            // Le relevé (`0x020F81B4`–`0x020F8214`).
            Reaction::GetUp(timer) => {
                let left = timer.left - 1;
                if left > 0 {
                    self.state = state::GET_UP;
                    self.clock = progress_ten(timer.total, left);
                }
            }
        }
    }

    /// Pendant la visée de la bombe, au sol (`S + 4` = 2, `0x020F66C0`–`0x020F6944`) `[CRA]`
    /// code lu : la direction visée part de notre centre, vers l'adversaire pendant le délai,
    /// vers le curseur ensuite ; à la fin de la salve, le regard s'y pose d'un coup. Puis le
    /// pivot, comme à l'arrêt mais avec ses propres états : un écart de plus de 22,5° (vu de
    /// dessus) lance un quart de tour en 3 pas de 15° **au pas suivant** (état 8 et horloge
    /// à 0 ce pas-ci), chaque pas de pivot avançant l'horloge de 5 images.
    fn bombing(
        &mut self,
        bombing: Bombing,
        before: &Mover,
        after: &Mover,
        ctx: &Context,
        look: &mut Vec3,
    ) {
        let Some(sight) = ctx.bomb else { return };
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let aim = if bombing.countdown > 0 {
            sight.foe_center - sight.own_center
        } else {
            let aim = sight.cursor - sight.own_center;
            // Le lancer pose le regard sur la visée ; une visée coupée par un coup reçu au même
            // pas (la boîte aux lettres, ouverte après la machine à états) ne le change pas
            // `[CRA][CONFIRMÉ EXP-070 : film des coups reçus, tour 1893]`. Mais si le dernier
            // obus est parti à ce pas-là, le regard est déjà posé quand le coup arrive, et le
            // Robo sursaute tourné vers sa visée `[CRA][CONFIRMÉ EXP-073 : free_fight, l'obus du
            // CPU parti à l'image 1 856, orientation relevée pendant ses 23 tours de sursaut]`.
            if sight.thrown || (after.bombing.is_none() && after.reaction.is_none()) {
                *look = flat(aim).normalize_or_up();
            }
            aim
        };
        // En l'air (`S + 1` = 2 au début du pas, `0x020F6818`) : état 22 ; le regard est la
        // direction visée **brute**, sans normalisation (film `pickup_bombe_air` : (40 ; −20,4 ;
        // 0)) ; pas de pivot.
        if before.walker.flag == 2 {
            self.state = state::BOMB_JUMP;
            *look = aim;
            return;
        }
        self.state = state::BOMB_STANCE;
        let gap = Angle::acos(
            flat(aim)
                .normalize_or_up()
                .dot(flat(*look).normalize_or_up()),
        );
        match self.turn {
            0 => {
                if gap.raw() > PIVOT_THRESHOLD {
                    self.turn = if aim.cross(*look).y.raw() > 0 { 3 } else { -3 };
                    self.clock = 0;
                }
            }
            t => {
                let (angle, next, pivot) = if t > 0 {
                    (Angle::ZERO - PIVOT, t - 1, state::BOMB_L90)
                } else {
                    (PIVOT, t + 1, state::BOMB_R90)
                };
                *look = look.rotate_y(angle).normalize_or_up();
                self.turn = next;
                self.state = pivot;
                self.clock = self
                    .clock
                    .wrapping_add(Fx32::from_int(15).div(Fx32::from_int(3)).raw());
            }
        }
    }

    /// Pendant un tir (`S + 4` = 1, `0x020F6560`) : salves et attente, puis vulnérabilité.
    fn shooting(&mut self, before: &Mover, ctx: &Context) {
        self.state = state::WPN_STANCE;
        let Some((gun, params)) = ctx.gun else { return };
        let Some(kind) = gun.kind else { return };
        // `0x020FBF9C` : −1,0 pendant les salves et l'attente, sinon l'avancement de la
        // vulnérabilité, sur la durée de base du bloc (sans le multiplicateur du corps).
        let recovery = gun.in_recovery(params).then(|| {
            let base = i16::from(params.block(kind).recovery);
            progress(base, gun.timer)
        });
        let airborne = before.walker.flag == 2;
        (self.state, self.clock) = match (airborne, recovery) {
            (false, None) => (state::WPN_STANCE, 0),
            (false, Some(p)) => (state::WPN_STIFF, p.raw() * 10),
            (true, None) => (state::WPN_JUMP, 0),
            (true, Some(p)) => (state::WPN_JUMP_STIFF, p.raw() * 10),
        };
    }
}
