//! Le combat, tour par tour : notre Robo, l'adversaire simulé, la caméra et l'arbitre
//! ([`Training::tick`]). Déplacé du client vers `hadron-sim` au palier 2 de l'intermède
//! « ménage et optimisation » (2026-11-22), sans changement de comportement ; le nom vient de
//! l'arène de test (le garage, touche R, EXP-017), où tout a commencé.
//!
//! Image : la photo du plateau au moment où le combat commence (les deux Robos à leur place, et
//! le caméraman à la sienne), puis chaque tour qui fait avancer la partie.
//!
//! Les chargements depuis la ROM (réglages, pose, arène, lieu du combat) sont dans
//! `hadron-assets` (`load_our_params`, `load_terrain`, `load_poser`, `Venue`…).

use crate::ai::waypoints::Waypoints;
use crate::animation::{Animator, BombSight, Context, EYE_OFFSET};
use crate::arena::ArenaMotion;
use crate::bomb::{Bomb, BombParams, Sphere, Surroundings, Victims};
use crate::bout::{Bout, Fade, Phase, SceneTurn, Turn, clamp_shown};
use crate::camera::{Camera, CameraParams, CameraView, IntroPath, Subject};
use crate::charge::{ChargeInput, ChargeParams};
use crate::collision::CollisionWorld;
use crate::dirt::{
    BodyStats, Dirt, DirtRules, FUSION_SOIL_LEVELS, ModeFactors, Multipliers, Soiling,
};
use crate::pause::{LAYOUT_FIGHT, LAYOUT_TRAINING, PauseMenu};
use hadron_fx::{Angle, Fx32, Vec3};

use crate::dummy::DummyAi;
use crate::effects::{ChargeGlow, EffectKind, EffectLengths, RoboEffects};
use crate::gun::{Aim, CrateHit, EffectBirth, Gun, GunParams, Strike};
use crate::hit::{Mailbox, START_HP, damage};
use crate::jets::Jets;
use crate::paint::{Colors, Paint};
use crate::pod::{Pod, PodParams, PodSurroundings};
use crate::pose::{BodyRig, Clip, aim_points, pose_points};
use crate::push::{Body, push_apart};
use crate::react::{Health, ReactParams, Rules};
use crate::soul::{FUSION_MODE, STAGE_STATE, Soul, SoulState, SoulUpdate, Stage};
use crate::sound::{
    Music, RoboSound, SoundRequest, StageSound, request_gun_sounds, request_sounds, robo_sounds,
};

/// Le fondu de la musique coupée au KO (`SoundBgmStop(0x20)`).
const KO_MUSIC_FADE: i32 = 0x20;

/// L'alerte des dernières secondes coupée, sans fondu (`StageSeStop(…, 4, 0)`).
const ALERT_STOP: SoundRequest = SoundRequest::StageStop {
    sound: StageSound::AlertTime,
    fade: 0,
};
use crate::vertical::Vertical;
use crate::walk::{Fought, Hits, Mover, MoverParams, PodOrder, Terrain, Walker};
use crate::{Buttons, KeyConfig, Pad, Rand};
use std::sync::Arc;

/// Le lancement depuis le cube, qui mène le combat jusqu'au coup d'envoi.
pub mod launch;
pub mod mind;

/// L'interrupteur des pièces mobiles de l'arène (`monde + 0x87F4`) : fermé pendant le
/// lancement, il s'ouvre au **2ᵉ** tour du combat (le premier tour de la phase 5 ne compte
/// pas) `[CRA][CONFIRMÉ EXP-036]` (relevé 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArenaGate {
    Closed,
    OpensNextTurn,
    Open,
}

/// Hauteur du sol (0,1) `[CRA][CONFIRMÉ EXP-017]` (relevé 4).
pub const FLOOR: Fx32 = Fx32::from_raw(410);

/// Position de départ de notre Robo et de l'adversaire (x = −60 et x = +60).
pub const OUR_START: Vec3 = Vec3::new(Fx32::from_int(-60), FLOOR, Fx32::ZERO);
pub const TARGET_START: Vec3 = Vec3::new(Fx32::from_int(60), FLOOR, Fx32::ZERO);

/// Direction de départ des deux Robos (`S + 0x94` de notre Robo à la première ligne `X`
/// des traces : (0, 0, 1)). Celle de l'adversaire : même valeur, vérifiée par le juge
/// `ai_fight` (EXP-062 : seize films en boucle fermée, direction de marche `S + 0x94` des
/// deux Robos comparée à chaque tour).
pub const START_DIRECTION: Vec3 = Vec3::new(Fx32::ZERO, Fx32::ZERO, Fx32::ONE);

/// Hauteur du point que la caméra vise sur `SP_07` et `SP_05` (`[Robo + 0x324]`, ≈ 7,44), la
/// valeur par défaut de [`Training::new`]. Pour un autre corps : `hadron_assets::load_aim_height`.
pub const AIM_HEIGHT: Fx32 = Fx32::from_raw(30473);

/// Les réglages de la caméra du combat (relevé 12 ; marge `cam + 0x94` = 38,0 ; lacet sans
/// bornes).
pub const CAMERA_PARAMS: CameraParams = CameraParams {
    fov_sin: Fx32::from_raw(1380),
    fov_cos: Fx32::from_raw(3857),
    margin: Fx32::from_int(38),
    yaw_max: 0,
    yaw_min: 0,
};

/// La caméra au premier pas relevé (`traces/walk_trace.log`, première ligne `D`), avec la
/// vitesse du lacet de l'arène de test (36 crans par pas, relevé 12 : la caméra tourne
/// lentement, sans fin).
pub const START_CAMERA: Camera = Camera {
    eye: Vec3::from_raw([0, 837_561, 772_590]),
    target: Vec3::from_raw([0, 834_561, 769_801]),
    pitch: Angle::from_raw(0x1C00),
    angle: Angle::ZERO,
    yaw: Angle::ZERO,
    yaw_speed: 36,
    distance: Fx32::ZERO,
    view: CameraView::Overhead,
    fade: Fx32::ZERO,
    clock: Fx32::ZERO,
};

/// Un Robo tel que la caméra le voit : sa position, et sa hauteur visée.
pub fn subject(position: Vec3, height: Fx32) -> Subject {
    Subject { position, height }
}

/// Ce que notre pistolet sait du duel (EXP-020) : le rayon de touche de l'adversaire et notre
/// attaque effective.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duel {
    /// `fx32 [fiche body + 0x23C]` de l'adversaire (`SP_05` : 3,7).
    pub target_radius: Fx32,
    /// Notre attaque effective au pistolet (`SP_07` propre : 312).
    pub attack: i32,
    /// La défense effective de l'adversaire (`u16 [objet + 0x7A4]`, `SP_05` propre : 256).
    pub target_defense: u16,
    /// Les rayons des cercles de poussée, le nôtre et celui de l'adversaire
    /// (`fx32 [fiche body + 0x238]` : 4,0 et 4,0).
    pub push_radii: (Fx32, Fx32),
}

/// Une option d'essai, absente du jeu : faire partir notre Robo (`ours`) ou l'adversaire
/// (`foe`) avec 1 PV, pour arriver tout de suite au KO et voir la fin du combat (choix du
/// développeur, 2026-11-20). Nous à 1 PV : une défaite au premier coup ; l'adversaire à 1 PV
/// et nous intacts : une victoire « PERFECT » (nos PV restent à 1 000, EXP-041).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OneHp {
    pub ours: bool,
    pub foe: bool,
}

impl OneHp {
    /// Les PV de départ `[nous, l'adversaire]`, ramenés à 1 là où l'option le demande.
    pub fn apply(self, [ours, foe]: [i32; 2]) -> [i32; 2] {
        [
            if self.ours { 1 } else { ours },
            if self.foe { 1 } else { foe },
        ]
    }
}

/// La Fusion pure telle que le combat la prépare (demande du développeur, 2026-11-20 : deux
/// cases du banc d'essai). Ce sont deux réglages du jeu : la préparation du combat l'autorise
/// ou non (`G + 0x20`, débloquée dans l'histoire), et donne la fraction de départ de la jauge
/// (`Soul::new`, `0x02101AD4`) `[CRA][code lu]`. Les combats relevés (garage, `stage001`) ne
/// l'autorisent pas (EXP-040, EXP-044) : c'est le défaut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FusionChoice {
    /// La Fusion pure est permise (préparation 1).
    pub allowed: bool,
    /// La jauge part pleine (fraction 256 / 256) ; sinon vide.
    pub full: bool,
}

impl FusionChoice {
    /// La jauge de départ, de maximum `max` (`cmn001 + 0x80`) ; pleine seulement si la fusion
    /// est permise.
    pub fn soul(self, max: i32) -> Soul {
        let full = self.allowed && self.full;
        Soul::new(max, i32::from(self.allowed), if full { 256 } else { 0 })
    }
}

/// La Fusion pure de notre Robo (EXP-032) et la saleté de ses pièces : la jauge, la saleté
/// et sa photo, et ce qu'il faut pour recalculer les multiplicateurs et les réglages des
/// jambes à chaque pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fusion {
    /// La jauge (`S + 0x2C8`).
    pub soul: Soul,
    /// La saleté des pièces ; `None` : coupée (arène de test du jeu : `[S + 0x32C]` = 0).
    pub dirt: Option<Dirt>,
    /// `S + 0x32C` (`RoboBody + 0x28`, posé par `MatchStart` depuis la fiche de combat
    /// `+0xC`) : `SoilRobo` salit les pièces ; `false` : la saleté garde ses niveaux (les
    /// multiplicateurs et les jambes les lisent toujours) mais rien ne s'y ajoute (l'arcade,
    /// la survie, la borne, l'essai de tir) `[CRA][code lu ; CONFIRMÉ EXP-074 : arcade_fusion,
    /// test_fire_gauge]`.
    pub soiling: bool,
    /// La photo d'avant la fusion (`S + 0x344`).
    pub before: Dirt,
    pub rules: DirtRules,
    pub stats: BodyStats,
    pub factors: ModeFactors,
    /// Les trois réglages des jambes avant leurs facteurs : vitesse maximale, hauteur du double
    /// saut (`S + 0x3A1C`), vitesse de l'airdash.
    pub base: [Fx32; 3],
    /// `body + 0x1FA` = 1 : la scène dessine le Robo 8,0 plus bas.
    pub steady: bool,
    /// Le Robo sur le théâtre, pendant la scène de la Fusion pure (relevé 7) ; `None` hors scène.
    pub stage: Option<Stage>,
    /// Les scènes déjà finies dans ce combat : les horloges de l'éclat et des anneaux de la
    /// scène ne reviennent pas à 0 d'une scène à l'autre (EXP-051).
    pub scenes: u32,
    /// L'écran du bas peut montrer la jauge de la fusion (EXP-045) ; `false` pour rejouer les
    /// relevés du garage, où la fusion est permise en écrivant dans la jauge mais où le HUD ne
    /// la montre pas (`H + 0xA8` = 0).
    pub hud: bool,
    /// La jauge montrée (`H + 0xA8`, `soul_gauge_shown` du match, que `HudInit` reçoit de la
    /// préparation du combat) : `Some` quand la préparation du jeu l'a posée
    /// (`hadron_assets::FusionPrep::apply`), montrée même si la fusion n'est pas permise
    /// (éteinte) ; `None` : montrée quand la fusion est permise. Les deux autres réglages
    /// viennent de la jauge : vivante si permise (`+0xB0`), « Tap for Soulboost » sauf en
    /// Fusion automatique (`+0xB4`) `[CRA][code lu : 0x020E5CAC ; CONFIRMÉ EXP-074]`.
    pub shown: Option<bool>,
    /// La « taille » du corps (`body + 0x24`) : l'argument de l'effet `SB_OFF` qui naît quand la
    /// jauge retombe à 10 (échelle = taille / 10, EXP-046).
    pub size: i32,
}

impl Fusion {
    /// La jauge à la fin du pas du Robo (EXP-032) : la saleté que ce pas a ajoutée (`soiling`,
    /// EXP-062 : tir, bombe, pod, airdash, coups reçus, lave), l'activation s'il vient de
    /// toucher l'écran au bout du tronc commun (`touched`), la mise à jour (le rinçage de la
    /// saleté), puis la photo et la salissure à la fin de la fusion.
    fn step(&mut self, touched: bool, soiling: Soiling) -> SoulUpdate {
        if self.soiling
            && !soiling.is_empty()
            && let Some(dirt) = &mut self.dirt
        {
            dirt.add(&self.rules, &soiling);
        }
        if touched {
            self.soul.try_activate(FUSION_MODE);
        }
        let active = self.soiling;
        let Fusion {
            soul,
            dirt,
            before,
            rules,
            ..
        } = self;
        let update = soul.update(|| {
            dirt.as_mut()
                .is_some_and(|dirt| dirt.rinse_toward(before, rules))
        });
        if update == SoulUpdate::Ended
            && let Some(dirt) = dirt
        {
            // La photo (`0x02052A04`), puis la salissure (`0x020E4FAC`, `SoilRobo` : saleté
            // active seulement).
            *before = *dirt;
            if active {
                dirt.soil(rules, FUSION_SOIL_LEVELS);
            }
        }
        update
    }

    /// La saleté que le jeu garde à la sortie du combat (`CombatMain`, à la fin de sa boucle) :
    /// pendant l'après-fusion (`Soul + 0x24` non nul), les compteurs reprennent leur copie
    /// (`DirtRestoreCopy`) ; encore en fusion automatique (état 3), le Robo est sali comme à la
    /// fin d'une fusion (`SoilRobo(body, 0, 4, 1)`) `[CRA][code lu, EXP-074]`. `None` : saleté
    /// coupée.
    pub fn settled_dirt(&self) -> Option<Dirt> {
        let mut dirt = self.dirt?;
        if self.soul.after != 0 {
            dirt = self.before;
        }
        if self.soiling && self.soul.state == SoulState::Boosted && self.soul.automatic {
            dirt.soil(&self.rules, FUSION_SOIL_LEVELS);
        }
        Some(dirt)
    }

    /// Les cinq multiplicateurs et les trois facteurs des jambes après la mise à jour de la
    /// jauge (`0x020F9944..0x020F9AE0`) ; `None` pour les multiplicateurs : inchangés (jauge
    /// activée ou en scène). `[CRA][CONFIRMÉ EXP-032]` (relevés 2 et 4).
    fn effects(&self, update: SoulUpdate) -> (Option<Multipliers>, [u16; 3]) {
        let one = [256; 3];
        match update {
            SoulUpdate::Boosted => (
                Some(Multipliers::of_mode(
                    &self.stats,
                    &self.factors,
                    self.soul.mode,
                )),
                one,
            ),
            SoulUpdate::Ended => (
                Some(Multipliers::of_mode(&self.stats, &self.factors, 0)),
                one,
            ),
            SoulUpdate::Calm if self.soul.state == SoulState::Idle => {
                let dirt = self.dirt.unwrap_or_else(|| Dirt::clean(&self.rules));
                (
                    Some(Multipliers::dirty(
                        &self.stats,
                        &self.factors,
                        &self.rules,
                        &dirt,
                    )),
                    self.rules.leg_factors(&dirt.legs),
                )
            }
            SoulUpdate::Calm => (None, one),
        }
    }
}

/// En Fusion pure automatique et en fusion (`SoulAutoFusing`, `0x02101744` : jauge en mode
/// automatique, état 3).
fn auto_fusing(fusion: Option<&Fusion>) -> bool {
    fusion.is_some_and(|f| f.soul.automatic && f.soul.state == SoulState::Boosted)
}

/// Un réglage des jambes × un facteur 8.8 (`0x020F9F58`, produit sans signe).
fn scaled(base: Fx32, factor: u16) -> Fx32 {
    Fx32::from_raw(((base.raw() as u32).wrapping_mul(u32::from(factor)) >> 8) as i32)
}

/// Un tour de chronologie sur le théâtre (EXP-032, relevé 7) : le dessin à l'image en cours
/// (son bassin, `S + 0x318`, tiré de la pose ; sans `poser`, l'animation seule avance), puis
/// la place qui glisse.
/// Le tour de la scène de la Fusion pure qui joue `SE_SOULBOOST1` (`FusionScene`, `0x1F`)
/// `[CRA][code lu ; CONFIRMÉ EXP-057]`.
const SOUL_BOOST_TURN: i32 = 31;

fn stage_turn(fusion: &mut Fusion, poser: Option<&Poser>, turn: i32, aim_height: Fx32) {
    let Some(stage) = &mut fusion.stage else {
        return;
    };
    let clip = poser.and_then(|p| Some((p, p.clips.get(STAGE_STATE)?.as_ref()?)));
    let (frames, pelvis) = match clip {
        Some((poser, clip)) => (
            clip.frame_count,
            crate::pose::pelvis_height(&poser.rig, clip, stage.frame, poser.body_scale),
        ),
        None => (u16::MAX, 0),
    };
    stage.after_draw(turn, frames, pelvis, aim_height, fusion.steady);
}

/// La copie figée du dessin d'un Robo, à la fin de son pas (nous ou l'adversaire, ADR-0014).
/// Rend la copie à dessiner (`None` : la pose du pas), l'image tenue, et « phase de charge
/// figée ».
///
/// - Un pas d'airdash classique (`S + 0x2A & 2`, `0x020F6EB4`) d'un corps à `body + 0x1BE` ≠ 0
///   (`frozen_rush`) est dessiné depuis la copie pendant l'élan ; la copie est refaite aux pas
///   de préparation et de fin (et pendant l'élan des autres corps), avant la mise à jour de
///   l'animation (EXP-025).
/// - L'attaque chargée (EXP-031) : à chaque pas du sous-état 8 (entrée et fin comprises), la
///   phase d'après le pas décide. Bit de `body + 0x272` mis : dessin figé, image tenue ; sinon,
///   la copie est refaite (`[sp + 0x2C]` = 1, `0x020F7C14`) ; au pas d'entrée, elle l'est
///   toujours (`0x020F6554`).
/// - Dessin figé avec de la préparation restante (`S + 0x24 > 0` après le décompte) : son
///   image n'avance pas (EXP-025 ; reposée par `0x020F9BD0`, et non par `0x020F4B40`, qui ne
///   règle que l'alpha : EXP-048) ; la copie suivante reprend donc toujours l'image du départ.
fn freeze_step(
    before: &Mover,
    mover: &Mover,
    animator: &Animator,
    frozen_rush: bool,
    sheet: Option<ChargeParams>,
    copy: &mut Option<FrozenDraw>,
    state_frames: &std::collections::BTreeMap<i32, i32>,
) -> (Option<FrozenDraw>, bool, bool) {
    let snapshot = || FrozenDraw {
        position: mover.walker.position,
        frame: state_frames.get(&animator.state).copied().unwrap_or(0),
    };
    let dash = before
        .airdash
        .filter(|a| a.kind == crate::walk::AirdashKind::Dash);
    let in_rush = dash.is_some_and(|a| a.prep_left <= 0 && a.dash_left != 0);
    if dash.is_some() && !(in_rush && frozen_rush) {
        *copy = Some(snapshot());
    }
    let charge_phase = mover.charging.or(before.charging).map(|c| c.phase);
    let charge_freeze = match (charge_phase, sheet) {
        (Some(phase), Some(params)) => params.freezes(phase),
        _ => false,
    };
    let entering = before.charging.is_none() && mover.charging.is_some();
    if charge_phase.is_some() && (!charge_freeze || entering) {
        *copy = Some(snapshot());
    }
    let frozen = copy.filter(|_| (dash.is_some() && frozen_rush) || charge_freeze);
    let held =
        frozen.is_some() && (mover.airdash.is_some_and(|a| a.prep_left > 0) || charge_freeze);
    (frozen, held, charge_freeze)
}

/// Les réglages de l'adversaire simulé : déplacements, collisions (sa bulle), réaction ; et,
/// quand il se bat (sous-étape 5, palier 3), son pistolet et son duel contre nous.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoeParams {
    pub mover: MoverParams,
    pub terrain: Arc<Terrain>,
    pub react: ReactParams,
    /// Un Basic Gun porté par `SP_05` (choix du palier 3 : dans le garage, il porte un
    /// pistolet factice, `LGU_DUMMY`, qui ne tire pas).
    pub gun: GunParams,
    /// Le duel inverse : notre rayon de touche, son attaque, notre défense.
    pub duel: Duel,
    /// De quoi poser ses os (`SP_05` + Basic Gun) : le centre de son corps (le point que
    /// notre pistolet vise) et le bout de son canon en sortent, comme pour notre Robo.
    pub poser: Arc<Poser>,
    /// Sa place de départ (celle du lieu du combat).
    pub start: Vec3,
    /// Son pod (celui de ses pièces, EXP-058), son attaque au pod, le rayon de sa sphère de
    /// touche (comme `Training::with_pod`) ; `None` : L ne fait rien.
    pub pod: Option<(PodParams, i32, Fx32)>,
    /// Sa bombe (celle de ses pièces), son attaque à la bombe, le rayon de sa sphère de
    /// touche (comme `Training::with_bomb`) ; `None` : R ne fait rien.
    pub bomb: Option<(BombParams, i32, Fx32)>,
    /// Sa Fusion pure au départ (10.4, palier 3 : sa dernière arme) ; `None` : le toucher ne
    /// fait rien.
    pub fusion: Option<Fusion>,
    /// Son attaque chargée (X au sol, fiche de son corps + 0x250, EXP-031), et celle en l'air
    /// des corps à `body + 0x1FA` = 2 (EXP-037) ; `None` : X ne fait rien (clôture de la
    /// Phase 10 : menée comme la nôtre, rôles inversés, ADR-0014).
    pub charge: Option<ChargeParams>,
    pub air_charge: Option<ChargeParams>,
}

/// L'adversaire simulé (EXP-022, choix du développeur) : un vrai Robo (gravité, collisions,
/// poussée, réaction aux coups). Sans IA ([`Foe::new`]), il ne bouge que sous nos coups ;
/// combattant ([`Foe::fighter`]), il est armé et piloté par l'IA factice
/// (`crate::dummy`, L2 ; la vraie IA viendra en Phase 10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Foe {
    pub mover: Mover,
    pub params: FoeParams,
    /// Ses PV, son usure, son invulnérabilité.
    pub health: Health,
    /// Son chef d'orchestre : ce que sa marionnette joue.
    pub animator: Animator,
    /// Son pistolet, s'il se bat.
    pub gun: Option<Gun>,
    /// Son IA factice, s'il se bat.
    pub brain: Option<DummyAi>,
    /// Sa manette virtuelle (la dernière lecture des boutons de son IA).
    pub pad: Pad,
    /// La manette imposée pour son prochain pas, telle qu'un film l'a écrite dans le jeu
    /// (`S₂ + 0x3ABC`, `+0x3ABE`, `+0x3AC0`, lignes `k` : EXP-026, relevé 5) ; consommée par
    /// [`Foe::step`]. Sans elle et sans IA, sa manette est vide (IA muette).
    pub scripted: Option<Pad>,
    /// Le bout de son canon et le centre de son corps (`S₂ + 0x308`), tirés de sa pose à la
    /// fin de son dernier pas : la poussée lit ce centre à la fin du même pas, notre
    /// pistolet le vise au pas suivant (il passe avant lui, EXP-021, relevé 2). `None` : la
    /// case de son état n'a pas d'animation.
    pub aim_points: Option<(Vec3, Vec3)>,
    /// Sa copie figée du dessin, l'image de chaque état à son dernier dessin, et la copie que
    /// son dernier pas a dessinée, avec « phase de charge figée » ([`freeze_step`], comme les
    /// nôtres) `[CRA][CONFIRMÉ EXP-062]` (`UG_01`, phase 0 de son attaque figée : le départ
    /// de sa bombe tiré de la copie).
    pub frozen: Option<FrozenDraw>,
    pub state_frames: std::collections::BTreeMap<i32, i32>,
    pub drawn_frozen: Option<FrozenDraw>,
    pub charge_frozen: bool,
    /// Le rouge de la lueur de son attaque chargée et la lueur de son pas, comme les nôtres
    /// ([`Training::charge_red`], [`Training::glowing`]) : dessin seulement.
    pub charge_red: i16,
    pub glowing: Option<u16>,
    /// Les deux horloges de son halo de charge (`E + 0x5A0` de son objet d'effets) et ses
    /// dessins à ce tour, comme les nôtres ([`Training::charge_glow`], [`Training::glows`]) :
    /// le jeu mène les deux Robos par les mêmes `UpdateRobo` et `UpdateBomb` (ADR-0014).
    pub charge_glow: ChargeGlow,
    pub glows: ChargeGlows,
    /// Ses réacteurs (EXP-050).
    pub jets: Jets,
    /// Son pod, s'il se bat et en porte un (10.4, palier 3a : mené comme le nôtre, ADR-0014).
    pub pod: Option<PodArm>,
    /// Sa bombe, s'il se bat et en porte une (10.4, palier 3b).
    pub bomb: Option<BombArm>,
    /// Sa Fusion pure, s'il se bat (10.4, palier 3c).
    pub fusion: Option<Fusion>,
    /// La mise à jour de sa jauge à son dernier pas, et ses couleurs après son dessin : sa
    /// peinture suit la même règle que la nôtre ([`Training::paint_foe`], M6-b).
    pub soul_update: Option<SoulUpdate>,
    pub after_draw: [Colors; 5],
}

/// Ce que l'adversaire lit de nous et du tour pour son pas ([`Foe::step`]).
pub struct FoeTurn<'a> {
    /// Notre position (sa cible).
    pub ours: Vec3,
    /// La ligne de vue que notre pas vient de calculer et d'écrire chez lui (`S₂ + 0`).
    pub sees: bool,
    /// Ce que l'arbitre impose aux coups (pas de dégâts pendant le KO, EXP-023).
    pub rules: Rules,
    /// Le combat est en cours (son IA joue).
    pub fighting: bool,
    /// L'angle avec lequel sa croix est lue.
    pub camera: Angle,
    /// Nous tirons (notre `Mover::shooting`), tels que notre pas de ce tour nous a laissés.
    pub other_shooting: bool,
    /// Son centre, puis le nôtre, au pas précédent (pour ses ordres au pod, comme les nôtres).
    pub centers: (Vec3, Vec3),
    /// Le rayon de notre sphère de touche (son `duel.target_radius`).
    pub our_radius: Fx32,
    /// Nous sommes en Fusion pure automatique (`SoulAutoFusing`), tels que notre pas de ce
    /// tour nous a laissés.
    pub other_auto_fusing: bool,
    /// Le monde des collisions.
    pub world: &'a CollisionWorld,
    /// Notre boîte aux lettres : son attaque chargée y dépose son coup (sa bombe et son pod y
    /// déposent les leurs après son pas, dans [`Training`]).
    pub our_mail: &'a mut Mailbox,
    /// Nous sommes protégés (`[S + 9]` ≠ 0) : sa ruée ne nous touche pas.
    pub our_guarded: bool,
}

/// Ce que rend [`Foe::step`] : les places de ses balles éteintes ([`Gun::quench`]), et les sons
/// des ordres à son pod (après ceux de sa machine à états).
pub struct FoeStepped {
    pub quenched: Vec<Vec3>,
    pub launch_sounds: Vec<RoboSound>,
    /// Sa ruée nous a touchés à ce pas ([`Fought::charge_hit`]).
    pub charge_hit: bool,
    /// Sa ruée laisse une trace à ses pieds à ce pas ([`Fought::charge_trail`]).
    pub charge_trail: Option<Vec3>,
    /// Sa jauge de Fusion pure retombe à 10 à ce pas : l'argument de son effet `SB_OFF`
    /// ([`Fusion::size`]).
    pub soul_off: Option<i32>,
}

impl Foe {
    /// Au départ de l'arène de test, en garde à sa place (direction de départ comme
    /// la nôtre, vérifiée par le juge `ai_fight`, voir [`START_DIRECTION`]).
    pub fn new(params: FoeParams) -> Self {
        let jump = params.mover.jump;
        Self {
            mover: Mover {
                walker: Walker {
                    position: params.start,
                    velocity: Vec3::ZERO,
                    direction: START_DIRECTION,
                    speed: Fx32::ZERO,
                    flag: 1,
                    ground: Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO),
                },
                vertical: Vertical::on_floor(&jump),
                airdashes: params.mover.airdash.count,
                airdash: None,
                orientation: Vec3::ZERO,
                shooting: None,
                bombing: None,
                podding: None,
                pausing: None,
                charging: None,
                halted_speed: None,
                cut_recovery: None,
                cut: Default::default(),
                down_flag: false,
                closed_flag: false,
                charge_flag: false,
                rush_flag: false,
                show_flags: 0,
                soiling: Default::default(),
                sounds: Default::default(),
                reaction: None,
                wall: Vec3::ZERO,
                blind_look: None,
                surface: crate::walk::Surface::default(),
            },
            params,
            health: Health::new(START_HP),
            animator: Animator::new(START_DIRECTION),
            gun: None,
            brain: None,
            pad: Pad::default(),
            scripted: None,
            aim_points: None,
            frozen: None,
            state_frames: Default::default(),
            drawn_frozen: None,
            charge_frozen: false,
            charge_red: 0,
            glowing: None,
            charge_glow: ChargeGlow::default(),
            glows: ChargeGlows::default(),
            jets: Jets::default(),
            pod: None,
            bomb: None,
            fusion: None,
            soul_update: None,
            after_draw: [Colors::START; 5],
        }
        .posed()
    }

    /// Sa jauge de la Fusion pure, à la fin de son pas comme la nôtre ([`Training::fuse`]) :
    /// la jauge et la saleté ([`Fusion::step`]), puis ses multiplicateurs et les réglages de
    /// ses jambes (la boue d'après la fusion les ralentit, EXP-062).
    /// Sa dorure : [`Training::paint_foe`]. Rend l'argument de l'effet `SB_OFF` au pas où sa
    /// jauge retombe à 10 ([`FoeStepped::soul_off`]).
    fn fuse(&mut self, touched: bool) -> Option<i32> {
        let fusion = self.fusion.as_mut()?;
        let update = fusion.step(touched, self.mover.soiling);
        self.soul_update = Some(update);
        let soul_off = fusion.soul.warns().then_some(fusion.size);
        let (multipliers, legs) = fusion.effects(update);
        let mover = &mut self.params.mover;
        mover.walk.max_speed = scaled(fusion.base[0], legs[0]);
        mover.airdash.double_jump_height = scaled(fusion.base[1], legs[1]);
        mover.airdash.dash_speed = scaled(fusion.base[2], legs[2]);
        let Some(m) = multipliers else {
            return soul_off;
        };
        // Rangés sur 16 bits par le jeu, lus signés (`ldrsh`) sauf la défense.
        self.params.duel.attack = i32::from(m.gun as i16);
        if let Some(arm) = &mut self.bomb {
            arm.attack = i32::from(m.bomb as i16);
        }
        if let Some(arm) = &mut self.pod {
            arm.attack = i32::from(m.pod as i16);
        }
        // Son attaque chargée, au sol et en l'air, comme la nôtre (`objet + 0x7A2`, EXP-037).
        for charge in [&mut self.params.charge, &mut self.params.air_charge]
            .into_iter()
            .flatten()
        {
            charge.damage = m.charge as i16;
        }
        self.params.react.defense = m.defense;
        soul_off
    }

    /// Le même adversaire, ses points de pose recalculés depuis sa position et son chef
    /// d'orchestre (à appeler après les avoir changés de l'extérieur, au départ d'un film).
    pub fn posed(mut self) -> Self {
        self.aim_points = self.pose();
        self
    }

    /// Le centre de son corps (`S₂ + 0x308`) à la fin de son dernier pas.
    pub fn center(&self) -> Option<Vec3> {
        self.aim_points.map(|(_, center)| center)
    }

    /// Sa pose d'à présent : le bout du canon et le centre du corps.
    fn pose(&self) -> Option<(Vec3, Vec3)> {
        self.params.poser.aim_points(&self.animator, &self.mover)
    }

    /// Au départ de l'arène de test, armé et piloté par l'IA factice.
    pub fn fighter(params: FoeParams) -> Self {
        let pod = params.pod.map(|(params, attack, own_radius)| PodArm {
            pod: Pod::default(),
            params,
            attack,
            own_radius,
        });
        let bomb = params.bomb.map(|(params, attack, own_radius)| BombArm {
            bomb: Bomb::default(),
            params,
            attack,
            own_radius,
            push: Vec3::ZERO,
        });
        Self {
            gun: Some(Gun::default()),
            brain: Some(DummyAi::default()),
            pod,
            bomb,
            fusion: params.fusion,
            ..Self::new(params)
        }
    }

    /// Un pas de l'adversaire simulé (après notre pistolet) : son IA choisit ses boutons (s'il
    /// en a une, et seulement pendant le combat : `fighting`), puis son `Mover` avec sa boîte
    /// aux lettres `mailbox` (nos coups de ce pas), puis son chef d'orchestre ; son pistolet
    /// reçoit l'ordre du pas (il le fait voler ensuite, dans [`Training`]). `ours` = notre
    /// position (sa cible), `sees` = la ligne de vue que notre pas vient de calculer et
    /// d'écrire chez lui (`S₂ + 0`, film `pickup_vue`).
    ///
    /// Rend les places de ses balles éteintes pendant ce pas ([`Gun::quench`]) : l'appelant y
    /// fait naître un `OVER_LOAD` chacune, dans son carnet (EXP-046).
    ///
    /// Le regard passé à la boîte est celui de son pas précédent : dans le jeu, c'est celui que
    /// sa machine à états vient de choisir (`sp + 0x13C`) ; sans IA, il ne change qu'en
    /// réaction, et la différence ne joue que sur « coup de face ou de dos » (L2).
    ///
    /// `rules` : ce que l'arbitre impose aux coups (pas de dégâts pendant le KO, EXP-023).
    ///
    /// `camera` : l'angle avec lequel sa croix est lue. Dans le jeu, c'est celui de la 2ᵉ
    /// caméra, identique à la nôtre dans l'arène de test `[CRA][CONFIRMÉ EXP-026]` (relevé 5 :
    /// 41 pas, direction voulue = `table[croix] + angle` sur 30 pas).
    pub fn step(&mut self, mailbox: &mut Mailbox, turn: FoeTurn) -> FoeStepped {
        let FoeTurn {
            ours,
            sees,
            rules,
            fighting,
            camera,
            other_shooting,
            centers,
            our_radius,
            world,
            our_mail,
            our_guarded,
            other_auto_fusing,
        } = turn;
        // Sa manette virtuelle : celle qu'un film impose, sinon celle de son IA, lue comme la
        // nôtre (appuis = boutons nouveaux) ; vide pendant le KO, comme celles que le
        // gestionnaire du KO passe au pas (EXP-023).
        let scripted = self.scripted.take();
        let pad = match (&mut self.brain, scripted) {
            (_, Some(pad)) if fighting => pad,
            (Some(brain), None) if fighting => {
                let held = brain.decide(self.mover.walker.position, ours, sees, camera);
                self.pad = self.pad.read(held);
                self.pad
            }
            _ => Pad::default(),
        };
        // Nous caché : son airdash sans croix garde son regard, comme le nôtre (EXP-025 ;
        // `[CRA][CONFIRMÉ EXP-074]` : `cmd010`, `TF_02`, `arcade_fusion`, tour 1 930).
        self.mover.blind_look = (!sees).then_some(self.animator.look);
        let before = self.mover;
        let from_front = self.health.from_front;
        let shake = self.health.shake;
        let mail_look = self.animator.look_before_mail(&self.mover, ours, sees);
        let fought = self.mover.step_fighting(
            pad,
            camera,
            ours,
            &self.params.mover,
            &self.params.terrain,
            self.gun.as_ref().map(|gun| (gun, &self.params.gun)),
            self.bomb.as_ref().map(|b| (&b.bomb, &b.params)),
            self.pod.as_ref().map(|p| (&p.pod, &p.params)),
            Hits {
                mailbox: &mut *mailbox,
                health: &mut self.health,
                params: &self.params.react,
                look: mail_look.0,
                moving_look: mail_look.1,
                sees,
                rules,
                auto_shield: auto_fusing(self.fusion.as_ref()) && !other_auto_fusing,
            },
            // Son attaque chargée, comme la nôtre : son centre du pas précédent, notre sphère
            // de touche (notre centre de ce tour, rafraîchi avant son pas), notre boîte.
            self.params.charge.as_ref().map(|params| ChargeInput {
                params,
                air_params: self.params.air_charge.as_ref(),
                center: centers.0,
                foe_sphere: Sphere {
                    center: centers.1,
                    radius: our_radius,
                },
                sees_foe: sees,
                foe_guarded: our_guarded,
                foe_mail: our_mail,
            }),
        );
        // Ses ordres à la bombe et au pod pendant son pas, comme les nôtres (rôles inversés).
        let mut launch_sounds = Vec::new();
        let (sight, pod_launch) = order_weapons(
            &fought,
            self.bomb.as_mut(),
            self.pod.as_mut(),
            &mut self.mover,
            &self.params.mover,
            Pair {
                own_center: centers.0,
                foe_center: centers.1,
                foe_position: ours,
                foe_radius: our_radius,
                world,
            },
            // Un corps à `body + 0x1FA` = 2 : celui qui a une attaque chargée en l'air.
            self.params.air_charge.is_some(),
            &mut launch_sounds,
        );
        let ctx = Context {
            bomb: sight,
            pod_launch,
            lava_span: self.params.react.long_down_time,
            sees,
            target: ours,
            max_speed: self.params.mover.walk.max_speed,
            airdash_prep: self.params.mover.airdash.prep_steps,
            gun: self.gun.as_ref().map(|gun| (gun, &self.params.gun)),
            from_front,
            shake,
            facing: fought.facing,
            eye: Vec3::from_raw(self.params.poser.rig.eye_offset),
            other_shooting,
        };
        self.animator.step(&before, &self.mover, &ctx);
        // Un sursaut de ce pas : de face ou de dos selon le regard de ce pas (`Fought::flinch_recoil`).
        if let Some(recoil) = fought.flinch_recoil {
            self.health.from_front = self.animator.look.dot(recoil) < Fx32::ZERO;
        }
        // Ses réacteurs, vers la fin de son `UpdateRobo` (`0x020F98E4`, EXP-050).
        self.jets.step(fought.jets);
        // Un tir qui part salit son pistolet (`GunOrder`, appelé par `UpdateRobo`, EXP-062).
        if let (Some(gun), Some(order)) = (&self.gun, fought.order) {
            self.mover.soiling.gun += i32::from(gun.soil_of(order, &self.params.gun));
        }
        let soul_off = self.fuse(fought.soul);
        // Un coup de lave déposé ce pas : sa direction est celle que `Mover` a rangée (le
        // vecteur `sp + 0x148`, `Mover::lava_direction`, EXP-049), ou, ce vecteur nul, le
        // regard de fin de pas, que le chef d'orchestre vient de calculer (EXP-052).
        if fought.lava_takes_end_look {
            mailbox.direction = self.animator.look;
        }
        // Sa pose, à la fin de son `UpdateRobo` (avant la poussée), comme la nôtre : depuis sa
        // copie figée s'il en a une à dessiner.
        let sheet = match self.mover.charging.or(before.charging) {
            Some(c) if c.air => self.params.air_charge,
            _ => self.params.charge,
        };
        let (frozen, held, charge_frozen) = freeze_step(
            &before,
            &self.mover,
            &self.animator,
            self.params.mover.airdash.frozen_rush,
            sheet,
            &mut self.frozen,
            &self.state_frames,
        );
        self.drawn_frozen = frozen;
        self.charge_frozen = charge_frozen;
        // La lueur de son attaque chargée (`0x020F9AE0`–`0x020F9B0C`, EXP-049), comme la nôtre.
        self.glowing = None;
        if let (Some(charge), Some(params)) = (self.mover.charging, sheet)
            && params.glows(charge.phase)
        {
            self.charge_red = (self.charge_red + 1).min(31);
            self.glowing = Some(self.charge_red as u16);
        }
        self.aim_points = match frozen {
            Some(f) => self
                .params
                .poser
                .frozen_aim_points(&self.animator, &self.mover, f),
            None => self.pose(),
        };
        if !held && let Some(frame) = self.params.poser.frame(&self.animator) {
            self.state_frames.insert(self.animator.state, frame);
        }
        // Mis à terre par une de nos balles : ses balles s'éteignent, avant l'annulation de son
        // tir (EXP-046).
        let quenched = match (&mut self.gun, fought.quench) {
            (Some(gun), true) => gun.quench(&self.params.gun),
            _ => Vec::new(),
        };
        if let (Some(gun), Some(order)) = (&mut self.gun, fought.order) {
            gun.obey(order, &self.params.gun);
        }
        FoeStepped {
            quenched,
            launch_sounds,
            charge_hit: fought.charge_hit,
            charge_trail: fought.charge_trail,
            soul_off,
        }
    }
}

/// Le pistolet de notre Robo, avec ses réglages, et la boîte aux lettres de l'adversaire
/// (ses coups reçus : notre pistolet y dépose les touches, EXP-020).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Armament {
    pub gun: Gun,
    pub params: GunParams,
    pub duel: Duel,
    /// La boîte aux lettres de l'adversaire : notre pistolet y dépose les coups, puis
    /// l'adversaire la lit (PV) et la vide, dans le même pas (EXP-020).
    pub foe: Mailbox,
    /// Les PV de l'adversaire (`S₂ + 0x34`).
    pub foe_hp: i32,
    /// La bombe de notre Robo, s'il en porte une (EXP-028) ; `None` : R ne fait rien.
    pub bomb: Option<BombArm>,
    /// Le pod de notre Robo, s'il en porte un (EXP-030) ; `None` : L ne fait rien.
    pub pod: Option<PodArm>,
    /// L'attaque chargée de notre corps (EXP-031) ; `None` : X ne fait rien.
    pub charge: Option<ChargeParams>,
    /// L'attaque chargée en l'air (corps à `body + 0x1FA` = 2, EXP-037) ; `None` : X en l'air
    /// ne fait rien.
    pub air_charge: Option<ChargeParams>,
}

/// Le pod de notre Robo et ce qu'il lit hors de lui (EXP-030).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PodArm {
    pub pod: Pod,
    pub params: PodParams,
    /// Notre attaque effective au pod (`s16 [objet + 0x7A0]`).
    pub attack: i32,
    /// Le rayon de notre sphère de touche (`body + 0x23C`) : le pod peut nous toucher.
    pub own_radius: Fx32,
}

/// La vitesse du curseur de la bombe (`[0x0210A80C + 0x4C]`, 4,0 par pas) `[CRA][CONFIRMÉ
/// EXP-028]` (relevés 7 et 8 : 4,0 dans les 15 scènes) ; d'où elle vient est `[INCONNU]`.
pub const CURSOR_SPEED: Fx32 = Fx32::from_int(4);

/// La bombe de notre Robo et ce qu'elle lit hors d'elle (EXP-028).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BombArm {
    pub bomb: Bomb,
    pub params: BombParams,
    /// Notre attaque effective à la bombe (`s16 [objet + 0x79E]`).
    pub attack: i32,
    /// Le rayon de notre sphère de touche (`body + 0x23C`) : la bombe peut nous toucher.
    pub own_radius: Fx32,
    /// La poussée du curseur (`0x0210A80C`) : la direction de la croix, écrite à chaque pas
    /// du Robo.
    pub push: Vec3,
}

/// Le bout du canon par rapport à notre Robo, au premier tir du relevé 4 (EXP-019) : devant
/// (vers l'adversaire), sur le côté et au-dessus, en 1/4096.
const MUZZLE_OFFSET: [i32; 3] = [31_516, 3_859, 34_557];
/// Le centre de notre corps, au-dessus de notre position (relevé 4).
const BODY_CENTER: Fx32 = Fx32::from_raw(25_128);

/// Les points de visée **approchés** (L2) : dans le jeu, ils viennent des os animés des Robos
/// (EXP-019, relevé 4), que le client ne calcule pas encore. Le canon est placé comme au
/// premier tir relevé, tourné vers l'adversaire ; la cible est à sa hauteur visée
/// `target_height` (à 0,03 près de celle du relevé).
pub fn approximate_aim(ours: Vec3, target: Vec3, target_height: Fx32) -> Aim {
    let up = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);
    let forward = Vec3::new(target.x - ours.x, Fx32::ZERO, target.z - ours.z).normalize_or_up();
    let side = forward.cross(up);
    let [ahead, aside, above] = MUZZLE_OFFSET.map(Fx32::from_raw);
    let muzzle = Vec3::mul_add(
        above,
        up,
        Vec3::mul_add(aside, side, Vec3::mul_add(ahead, forward, ours)),
    );
    Aim {
        muzzle,
        target: target + Vec3::new(Fx32::ZERO, target_height, Fx32::ZERO),
        own_center: ours + Vec3::new(Fx32::ZERO, BODY_CENTER, Fx32::ZERO),
    }
}

/// Ce qu'il faut pour poser notre Robo au bit près (EXP-019, sous-étape 2, palier 2) : son
/// corps, ses animations (une par case de la table), l'os `nul_shot` de son pistolet,
/// l'échelle de son corps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poser {
    pub rig: BodyRig,
    pub clips: Vec<Option<Clip>>,
    /// L'animation de l'état 37 (`cmn001 + 0x84`, `ATK_UG05B`), hors de la table : sa case
    /// 37 y est `DICE_TOP_BS` (EXP-037, `hadron_assets::load_alt_attack_clip`).
    pub alt_attack: Option<Clip>,
    pub muzzle: [i32; 3],
    /// `[body + 0x244]` (`Body::model_scale`) : 1,0 pour `SP_07`, 1,5 pour `LR_01`.
    pub body_scale: i32,
}

/// La copie figée du dessin (`S + 0x88`, `S + 0x6C`) : position et image d'animation (EXP-025).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrozenDraw {
    pub position: Vec3,
    pub frame: i32,
}

impl Poser {
    /// L'animation jouée dans l'état `state` : la case `state` de la table, sauf l'état 37,
    /// chargé à part (`cmn001 + 0x84`, [`Poser::alt_attack`]) `[CRA][CONFIRMÉ EXP-037]`.
    pub fn clip(&self, state: i32) -> Option<&Clip> {
        if state == crate::charge::ALT_ATTACK_STATE {
            return self.alt_attack.as_ref();
        }
        self.clips.get(usize::try_from(state).ok()?)?.as_ref()
    }

    /// L'image posée ce pas pour l'état d'`animator` (`None` si sa case est vide).
    pub fn frame(&self, animator: &Animator) -> Option<i32> {
        let clip = self.clip(animator.state)?;
        Some(animator.frame(clip.frame_count))
    }

    /// Comme [`Poser::aim_points`], dessiné depuis la copie figée `frozen` : le bout du canon
    /// part de la position et de l'image figées ; le centre du corps garde la vraie position,
    /// avec le décalage du bassin de la pose figée (`0x020F9BD0`–`0x020F9BEC`, puis
    /// `0x020F9C50`) `[CRA][CONFIRMÉ EXP-025]`.
    pub fn frozen_aim_points(
        &self,
        animator: &Animator,
        mover: &Mover,
        frozen: FrozenDraw,
    ) -> Option<(Vec3, Vec3)> {
        let clip = self.clip(animator.state)?;
        let transforming = mover
            .airdash
            .is_some_and(|a| a.kind == crate::walk::AirdashKind::Transform);
        let at = |position: Vec3| {
            aim_points(
                &self.rig,
                clip,
                frozen.frame,
                position,
                animator.rotation,
                self.body_scale,
                self.muzzle,
                transforming,
            )
        };
        let (muzzle, _) = at(frozen.position);
        let (_, center) = at(mover.walker.position);
        Some((muzzle, center))
    }

    /// Le point de départ de la bombe du Robo `mover`, posé par `animator` (case 30,
    /// [`crate::pose::PosePoints::bomb_start`]) ; dessiné depuis la copie figée `frozen`
    /// s'il y en a une, comme le bout du canon.
    pub fn bomb_start(
        &self,
        animator: &Animator,
        mover: &Mover,
        frozen: Option<FrozenDraw>,
    ) -> Option<Vec3> {
        let clip = self.clip(animator.state)?;
        let transforming = mover
            .airdash
            .is_some_and(|a| a.kind == crate::walk::AirdashKind::Transform);
        let (frame, position) = match frozen {
            Some(f) => (f.frame, f.position),
            None => (animator.frame(clip.frame_count), mover.walker.position),
        };
        Some(
            pose_points(
                &self.rig,
                clip,
                frame,
                position,
                animator.rotation,
                self.body_scale,
                self.muzzle,
                transforming,
            )
            .bomb_start,
        )
    }

    /// La hauteur du bassin du Robo posé par `animator` (`S + 0x318`, que lit
    /// `RoboBodyGetRootY`) : [`crate::pose::pelvis_height`] à son image du pas.
    pub fn pelvis_height(&self, animator: &Animator) -> Option<Fx32> {
        let clip = self.clip(animator.state)?;
        let frame = animator.frame(clip.frame_count);
        Some(Fx32::from_raw(crate::pose::pelvis_height(
            &self.rig,
            clip,
            frame,
            self.body_scale,
        )))
    }

    /// Le bout du canon et le centre du corps du Robo `mover`, posé par `animator`
    /// (`None` si la case de l'état n'a pas d'animation).
    pub fn aim_points(&self, animator: &Animator, mover: &Mover) -> Option<(Vec3, Vec3)> {
        // En transformation (`S + 4` = 7) au moment du dessin, c'est-à-dire après le pas.
        let transforming = mover
            .airdash
            .is_some_and(|a| a.kind == crate::walk::AirdashKind::Transform);
        let clip = self.clip(animator.state)?;
        Some(aim_points(
            &self.rig,
            clip,
            animator.frame(clip.frame_count),
            mover.walker.position,
            animator.rotation,
            self.body_scale,
            self.muzzle,
            transforming,
        ))
    }

    /// Les matrices de chaque morceau du corps du Robo `mover`, posé par `animator`, au
    /// moment où la puce le dessine (Phase 9, EXP-038 : la matrice des directions éclaire
    /// ses sommets) ; `None` si la case de l'état n'a pas d'animation. Mêmes entrées que
    /// [`Poser::aim_points`] (dessin non figé).
    pub fn draw_matrices(
        &self,
        animator: &Animator,
        mover: &Mover,
    ) -> Option<Vec<crate::pose::DrawnPiece>> {
        self.draw_engine(animator, mover).map(|(drawn, _)| drawn)
    }

    /// Comme [`Poser::draw_matrices`], avec la puce géométrique telle que la recette du corps
    /// la laisse (ses cases 26 à 30, où se posent les pièces : `hadron_client::software`).
    pub fn draw_engine(
        &self,
        animator: &Animator,
        mover: &Mover,
    ) -> Option<(
        Vec<crate::pose::DrawnPiece>,
        hadron_fx::geometry::GeometryEngine,
    )> {
        self.draw_engine_with(self.clip(animator.state)?, animator, mover)
    }

    /// Comme [`Poser::draw_engine`], l'animation prise dans la case `slot` de la **table**,
    /// sans le détour de l'état 37 : le Robo dans son dé ouvert (état 38) joue la case 37 +
    /// face − 1 (`DICE_*`) ; sur le smiley (face 1), c'est la case 37 elle-même, que l'état 37
    /// (variante de l'attaque chargée) ne doit pas remplacer `[CRA][CONFIRMÉ EXP-053]`
    /// (relevé 2 ; essai du développeur).
    pub fn draw_engine_table(
        &self,
        slot: usize,
        animator: &Animator,
        mover: &Mover,
    ) -> Option<(
        Vec<crate::pose::DrawnPiece>,
        hadron_fx::geometry::GeometryEngine,
    )> {
        self.draw_engine_with(self.clips.get(slot)?.as_ref()?, animator, mover)
    }

    fn draw_engine_with(
        &self,
        clip: &Clip,
        animator: &Animator,
        mover: &Mover,
    ) -> Option<(
        Vec<crate::pose::DrawnPiece>,
        hadron_fx::geometry::GeometryEngine,
    )> {
        let transforming = mover
            .airdash
            .is_some_and(|a| a.kind == crate::walk::AirdashKind::Transform);
        Some(crate::pose::draw_engine(
            &self.rig,
            clip,
            animator.frame(clip.frame_count),
            mover.walker.position,
            animator.rotation,
            self.body_scale,
            transforming,
        ))
    }
}

/// Le Robo est-il dessiné à moitié transparent à ce pas ? `UpdateRobo` (`0x020F9B1C`–
/// `0x020F9B88`), juste avant le dessin, règle l'alpha du corps, du pistolet, de la bombe, du
/// pod et des jambes (`0x020A6E70`, tous les matériaux d'un modèle) : **16** (`0x020F4B40`)
/// si l'une de ces conditions tient, sinon 31 (`0x020F4AE4`) `[CRA][code lu ; EXP-048]` :
/// - élan d'airdash d'un corps à dessin figé (`S + 0x2A` & 2, `body + 0x1BE` ≠ 0) dont la
///   préparation est finie (`S + 0x24` ≤ 0) : [`Mover::rush_flag`], posé jusqu'au pas de fin
///   compris ; un coup qui coupe l'élan fait compter à `S + 0x24` son sursaut
///   `[CRA][code lu ; CONFIRMÉ EXP-074 : notes_soulboost, images 1 406 et 1 407, 1 432 et 1 433]` ;
/// - dessin figé de l'attaque chargée (`S + 0x2A` & `0x20` et le bit de la phase dans
///   `body + 0x272`) : `charge_freeze` ;
/// - invulnérable (`S + 9` ≠ 0) : [`Health::guard`].
///
/// Image : un Robo qui vient d'être mis à terre clignote en fantôme le temps de son
/// invulnérabilité ; sur la lave, on voit la lave à travers lui.
fn robo_translucent(
    mover: &Mover,
    frozen_rush: bool,
    charge_freeze: bool,
    health: &Health,
) -> bool {
    // `S + 0x24` : la préparation de l'élan ; au pas de fin, finie ; un coup accepté à ce pas lui
    // fait compter son sursaut (`Mover::launch`) : pas transparent.
    let count = match (mover.airdash, mover.reaction) {
        (Some(a), _) => a.prep_left,
        (None, Some(r)) => r.timer().left,
        (None, None) => 0,
    };
    let rushing = mover.rush_flag && count <= 0;
    (frozen_rush && rushing) || charge_freeze || health.guard != 0
}

/// Ce que notre Robo a dessiné de son halo de charge à un tour (`ChargeEffect`), dans
/// l'ordre de la liste du jeu `[CRA][code lu]` : celui du pod à la fin d'`UpdateRobo`
/// (`0x020F9CB0`, après nos effets ; sa place, la case 26 de la pose, `S + 0x3434`, est lue
/// pendant le dessin du Robo), puis celui de la bombe dans `UpdateBomb` (`0x020EB2DC`, après
/// nos balles ; à son point de départ `bombe + 0x3C`). Chacun garde les images du halo de son
/// appel : les deux appels avancent les mêmes horloges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChargeGlows {
    pub pod: Option<ChargeGlow>,
    pub bomb: Option<(Vec3, ChargeGlow)>,
}

/// Ce que le client simule de l'arène de test : la caméra, notre Robo (qui marche, saute, fait
/// des airdashes et tire), l'adversaire (simulé sans IA, [`Training::with_foe`] : il ne bouge
/// que sous nos coups ; ou posé par un film) et la manette.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Training {
    pub camera: Camera,
    /// La caméra de l'adversaire (le second joueur, `UpdateCameras`), jamais montrée : sa croix et
    /// son IA lisent son angle. Toujours en vue habituelle : *REAR* ne change que la nôtre
    /// `[CRA][code lu ; CONFIRMÉ EXP-074]`.
    pub foe_camera: Camera,
    pub mover: Mover,
    pub params: MoverParams,
    /// L'arène des collisions et la bulle de notre Robo ; `None` : sol plat sans obstacle
    /// (comme avant la Phase 6). Partagée (`Arc`) : la copier à chaque pas serait inutile.
    pub terrain: Option<Arc<Terrain>>,
    /// La dernière lecture de la manette : c'est elle que le prochain pas utilise.
    pub pad: Pad,
    /// La configuration des touches de notre joueur (*System* ; `Match + 0xB8`) : `pad` est en
    /// touches du jeu, la manette tenue est traduite à chaque lecture.
    pub keys: KeyConfig,
    pub target: Vec3,
    /// La ligne de vue entre les deux Robos (`S + 0`), telle que le **prochain** pas la lit :
    /// calculée à la fin de chaque pas (voir [`Training::look`]).
    pub sees: bool,
    /// Pas faits depuis le début.
    pub steps: u64,
    /// Le pistolet de notre Robo ; `None` : B ne fait rien (comme avant la Phase 7).
    pub armament: Option<Armament>,
    /// Le générateur aléatoire du combat (EXP-015). Le jeu y tire aussi ailleurs à chaque pas
    /// (tirages pas encore simulés) : ses valeurs ne suivent pas encore celles du jeu.
    pub rand: Rand,
    /// Les points de visée imposés pour le prochain pas (ceux du jeu, quand un film les
    /// donne) ; `None` : ceux de la pose ([`Training::computed_aim`]), sinon
    /// [`approximate_aim`].
    pub aim: Option<Aim>,
    /// Le centre de l'adversaire **à la fin** du prochain pas (`[objet + 4]` rafraîchi par son
    /// `UpdateRobo`, après notre pistolet), celui que lit la poussée (EXP-021, relevé 2) ;
    /// un film le donne (le point visé de son pas suivant). `None` : celui de la pose de
    /// l'adversaire simulé ([`Foe::center`]), sinon le point approché.
    pub foe_center: Option<Vec3>,
    /// Le chef d'orchestre de notre Robo : état, horloge d'animation, regard, orientation
    /// (`crate::animation`, EXP-019 relevé 14).
    pub animator: Animator,
    /// De quoi poser notre Robo ; `None` : points de visée approchés.
    pub poser: Option<Arc<Poser>>,
    /// Les points de visée tirés de la pose au dernier pas : bout du canon et centre de notre
    /// corps ; point visé = centre de l'adversaire simulé, tiré de **sa** pose
    /// ([`Foe::center`]) ; approché seulement pour un adversaire posé par un film.
    pub computed_aim: Option<Aim>,
    /// L'adversaire simulé ; `None` : il est posé de l'extérieur (`target`, par un film).
    pub foe: Option<Foe>,
    /// Nos PV, notre usure, notre invulnérabilité.
    pub health: Health,
    /// Les PV de départ `[nous, l'adversaire]` notés par la fiche de match (`rec + 4` : la
    /// jauge et « DANGER » du HUD), si [`Self::with_start_hp`] les a posés ; l'option d'essai
    /// des PV à 1 ([`Self::with_hp`]) ne les change pas, comme le script de relevé
    /// `npc_one_hp.lua`, qui n'écrit que les PV courants `[CRA][CONFIRMÉ EXP-070 : captures]`.
    pub start_hp: Option<[i32; 2]>,
    /// Notre boîte aux lettres : le pistolet de l'adversaire y dépose ses coups.
    pub mailbox: Mailbox,
    /// Nos réglages de réaction (`SP_07`) ; `None` : notre Robo ne peut pas être touché
    /// (comme avant le palier 3 ; c'est le cas des films, où personne ne nous tire dessus).
    pub react: Option<ReactParams>,
    /// L'arbitre (EXP-023) : phase du combat, fondu, compteur de tours. Par défaut, comme au
    /// garage : drapeau « pas de KO » levé.
    pub bout: Bout,
    /// Le menu de pause (EXP-064) : ouvert par Start pendant le combat.
    pub pause: PauseMenu,
    /// L'esprit de l'adversaire (le cerveau du jeu, [`mind::FoeMind`]) ; `None` : l'IA factice.
    pub mind: Option<mind::FoeMind>,
    /// Les tours d'ouverture qui restent, avant le premier pas d'un combat sans lancement
    /// ([`Training::open_without_launch`]).
    pub opening: u8,
    /// Le trajet de l'intro de l'arène et les pas de caméra en mode 1 (l'intro) qui restent,
    /// pendant l'ouverture d'un combat sans lancement et au premier pas.
    pub intro_camera: Option<(Arc<IntroPath>, u8)>,
    /// Les pas de combat joués pendant le combat (phase 5) : la pendule du jeu (`[HUD + 0x7C]`,
    /// + 1 juste après chaque pas de la phase 5, `0x020E6940`) `[CRA][code lu ; CONFIRMÉ
    /// EXP-041, relevé 9]`, d'où la durée du combat jugée à la fin (sans limite de temps).
    pub fight_steps: u32,
    /// La limite de temps du match en secondes (`Match.time_limit`, `MatchSetTimeLimit`) : la
    /// pendule part de `limite × 30` et perd 1 à chaque pas (`MatchStart` : `Hud + 0x80` =
    /// −1) ; 0 : sans limite, elle compte les pas `[CRA][code lu ; CONFIRMÉ EXP-068]`.
    pub time_limit: u32,
    /// Le mode du match (`Match.mode`, `+0xCC`) : celui du mode de jeu ; 6 pour le rêve de
    /// l'ouverture (`GameModeSet(6)`, demande 2 d'`UpperLoopB`) `[CRA][CONFIRMÉ EXP-073]`, 0 par
    /// défaut. En mode 6, la pendule à 0 finit le combat en fondu, sans « TIME UP ».
    pub game_mode: u8,
    /// La démo de combat de l'écran-titre (`Match.flags & 0x10000`, mode 9) : sa durée en
    /// secondes (`DemoEntry + 0x34`). `None` : un combat ordinaire.
    pub demo_seconds: Option<u32>,
    /// Dans une démo : une vraie touche A, B ou Start tenue, ou le vrai stylet posé après 5
    /// enregistrements rejoués, à la dernière lecture de la manette (`PadReplayLiveButtons`
    /// masque `0xB`, `PadReplayLiveTouchPressed`) ; le client le pose après chaque tour.
    pub demo_live: bool,
    /// Les centres des deux Robos (`[objet + 4]`) lus par la dernière poussée : un tour sans
    /// pas (ralenti du KO) repousse encore avec eux, seul `UpdateRobo` les rafraîchit.
    pub centers: Option<(Vec3, Vec3)>,
    /// Les repères de l'IA de l'arène, rafraîchis un par tour comme au dessin de l'arène
    /// (`crate::ai::waypoints`) ; `None` : l'arène n'en a pas de connus.
    pub waypoints: Option<Waypoints>,
    /// Les hauteurs visées `[S + 0x324]` de notre Robo et de l'adversaire
    /// (`hadron_assets::load_aim_height`) : caméra, ligne de vue, visée approchée.
    pub heights: (Fx32, Fx32),
    /// La copie figée du dessin de notre Robo (`S + 0x88`, `S + 0x6C`), mise à jour aux pas
    /// qui posent `[sp + 0x2C]` (`0x020F9828`) ; un corps à `body + 0x1BE` ≠ 0 est dessiné
    /// depuis elle pendant l'élan d'un airdash (EXP-025).
    pub frozen: Option<FrozenDraw>,
    /// La copie figée à dessiner à ce pas (élan d'un airdash, phases figées de l'attaque
    /// chargée), comme celle de l'adversaire (`Foe::drawn_frozen`) ; `None` : la pose du pas.
    pub drawn_frozen: Option<FrozenDraw>,
    /// L'image de l'objet d'animation de chaque état (`[S + 0x1C8 + 4 × état]`), telle que sa
    /// dernière mise à jour l'a laissée : le jeu a un objet par état, et chacun garde son image.
    /// La copie figée reprend celle de l'état en cours, **avant** la mise à jour du pas
    /// (`0x020F9828`, puis `0x020F9B7C`).
    pub state_frames: std::collections::BTreeMap<i32, i32>,
    /// Le point de départ de la bombe imposé pour le prochain pas (`bombe + 0x3C`, celui du
    /// jeu quand un film le donne) ; `None` : celui de la pose (case 30), sinon approché (le
    /// centre de notre corps).
    pub bomb_start: Option<Vec3>,
    /// La Fusion pure de notre Robo (EXP-032) ; `None` : le toucher ne fait rien.
    pub fusion: Option<Fusion>,
    /// Vrai : le pas ne fait pas celui de la caméra (pendant la phase 4 du lancement, c'est
    /// l'arbitre du lancement qui filme : `hadron_client::launch`).
    pub hold_camera: bool,
    /// Les réglages de notre caméra (bornes du lacet de l'arène : `hadron_assets::Venue::camera_params`).
    pub camera_params: CameraParams,
    /// Faux dans un combat de rue : Select ne donne pas la vue REAR (le jeu saute la
    /// bascule quand la fiche + 0x17C ≠ 0, `[CRA][CONFIRMÉ EXP-036]`, relevé 3).
    pub rear_view: bool,
    /// Ce qui bouge dans l'arène (EXP-036, palier 3) : avancé au début de chaque pas, avant
    /// les Robos, puis écrit dans les mondes des collisions des deux Robos.
    pub arena: ArenaMotion,
    /// L'interrupteur des pièces mobiles (`monde + 0x87F4`).
    pub arena_gate: ArenaGate,
    /// Les coups portés aux caisses par les pistolets pendant ce tour : retirés des PV des
    /// caisses au début du tour suivant, juste avant le passage du décor qui éteint une
    /// caisse sans PV (dans le jeu, les PV changent tout de suite ; ils ne servent qu'à ce
    /// passage, EXP-036 relevé 20).
    pub crate_hits: Vec<CrateHit>,
    /// Pendant le lancement, pour notre Robo puis l'adversaire : le centre de son corps s'il
    /// est encore dans son dé, `None` sinon. Un Robo qui se déploie ne fait pas de pas, mais
    /// on peut le toucher, et sa boîte aux lettres garde les coups jusqu'à son premier pas de
    /// combat (dégâts et réaction) `[CRA][CONFIRMÉ EXP-034]` (relevé 11).
    pub deploying: [Option<Vec3>; 2],
    /// Les positions de notre Robo et de l'adversaire **juste avant** la poussée de ce tour
    /// (`PushRobos`), `None` si elle n'a pas eu lieu. Chaque Robo est dessiné pendant son
    /// `UpdateRobo` (`DrawRobo` et son ombre `DrawShadowVolume`, appelés depuis `UpdateRobo` à
    /// `0x020F9BEC`–`0x020F9C20`), donc pendant `CombatTick` (`0x020E6934`), avant
    /// `PushRobos` (`0x020E6D60`, plus loin dans `CombatMain`) : la poussée d'un tour ne se
    /// voit qu'au dessin du tour suivant `[CRA][code lu ; CONFIRMÉ EXP-046 : bomb007, bomb036]`.
    /// Voir [`Training::drawn_mover`].
    pub before_push: Option<[Vec3; 2]>,
    /// Le carnet des effets de notre Robo, puis de l'adversaire (`E = S + 0x3A4`, EXP-046), tel
    /// qu'il est **dessiné** à ce tour : il vieillit à la fin de l'`UpdateRobo` de son Robo
    /// (juste avant son dessin) ; les effets nés pendant cet `UpdateRobo` (attaque chargée,
    /// balles éteintes, `KABE_HIT`, `SB_OFF`) y sont déjà ; ceux nés ensuite dans le pistolet
    /// attendent dans [`Training::fresh_effects`] `[CRA][CONFIRMÉ EXP-046]` (relevé
    /// `effects_probe.lua`, onze scènes : lignes `E`).
    pub effects: [RoboEffects; 2],
    /// Les effets nés dans le pistolet de chaque Robo à ce tour (appels 12 à 16), après la
    /// mise à jour de son carnet. Image : le confetti est déjà dans la boîte, mais il est posé
    /// après la photo du tour ; on ne le verra qu'au tour suivant. Dans le jeu, ils sont déjà
    /// en tête de la liste ; ici, ils y entrent au début du tour suivant
    /// ([`Training::settle_effects`]), ce qui revient au même : rien ne touche aux carnets
    /// entre-temps. Ainsi [`Training::effects`] reste exactement ce que le jeu dessine.
    pub fresh_effects: [Vec<EffectBirth>; 2],
    /// Les sons demandés pendant le dernier tour (pas du combat, tour de scène, tour du KO),
    /// dans l'ordre du jeu (EXP-057, palier 2) : vidé au début de chaque tour et de chaque
    /// pas.
    pub sounds: Vec<SoundRequest>,
    /// Les deux horloges du halo de charge de notre Robo (`E + 0x5A0`), qui ne tournent que
    /// pendant une charge (bombe ou pod) et ne reviennent jamais à 0 d'elles-mêmes (celles de
    /// l'adversaire : [`Foe::charge_glow`]).
    pub charge_glow: ChargeGlow,
    /// Les dessins du halo de notre Robo à ce tour, chacun à ses images du moment.
    pub glows: ChargeGlows,
    /// Nos réacteurs (EXP-050 ; ceux de l'adversaire : [`Foe::jets`]).
    pub jets: Jets,
    /// Notre Robo, puis l'adversaire, dessinés à moitié transparents à ce tour (alpha 16 sur
    /// le corps et les quatre pièces : [`robo_translucent`]).
    pub translucent: [bool; 2],
    /// Le rouge de la lueur de l'attaque chargée de notre Robo (`s16 S + 0x1C`) : + 1 à chaque
    /// pas où il rougeoie, plafonné à 31, remis à 0 seulement à la création du Robo
    /// (`0x020FB3C8`) : il reste à 31 après la première ruée `[CRA][code lu ; EXP-049]`.
    pub charge_red: i16,
    /// La lueur de ce pas, si notre Robo rougeoie : l'ambiante (canal rouge, 0 à 31) de son
    /// corps et de ses quatre pièces pour ce dessin seulement (`ChargeGlow`, `0x020F4C2C`,
    /// entre `ResetRoboColors` et le dessin).
    pub glowing: Option<u16>,
    /// La peinture de notre Robo, puis de l'adversaire, pour le dessin de ce tour (EXP-051) :
    /// dorure pendant la Fusion pure, sinon la teinte de saleté du tour d'avant
    /// ([`crate::paint`]) ; l'adversaire, la sienne ([`Training::paint_foe`]).
    pub paint: [Paint; 2],
    /// Les couleurs de nos cinq modèles recalculées après notre dessin (`ResetRoboColors`, puis
    /// `ApplyPartTint`) : celles du dessin suivant.
    after_draw: [Colors; 5],
    /// La couleur de saleté maximale de nos cinq fiches (`c1` d'`ApplyPartTint`) :
    /// [`Training::with_dirt_colors`] ; par défaut, la couleur de départ.
    pub dirt_colors: [[u8; 3]; 5],
    /// Ce qu'a rendu la mise à jour de notre jauge à ce tour (`None` : pas de Fusion pure).
    soul_update: Option<SoulUpdate>,
    /// Le tour joué était un tour de la chronologie de la scène de la Fusion pure, le dernier
    /// compris : le théâtre à dessiner, tel que ce tour l'a laissé (EXP-051). `None` : un tour
    /// de combat, ou un tour de fondu.
    pub theatre: Option<Stage>,
    /// Le tour joué était un tour du fondu d'entrée de la scène : l'arène seule à dessiner,
    /// sans les Robos (`FusionScene` : `DrawArena`) (EXP-051).
    pub scene_fading: bool,
    /// Le tour joué était un tour de dessin seul (`CombatDrawOnly` : le ralenti du KO, la
    /// pause, le fondu de sortie) : son dessin suit un autre ordre (balles, bombes, pods et
    /// effets avant les Robos et leurs ombres) `[CRA][code lu ; CONFIRMÉ EXP-071 : polygones
    /// relevés]`.
    pub draw_only: bool,
    /// Le tour joué était un tour de la scène de la Fusion pure (`FusionScene`, phases 0x10 et
    /// 0x11) : l'arène dessinée (`DrawArena`) sans avancer ses horloges, comme la pause
    /// `[CRA][code lu : CombatMain, aucun ArenaAnimStep sur ces phases]`.
    pub scene_draw: bool,
    /// Le tour joué était un tour de la pause (`PhasePause`) : les Robos (`CombatDrawOnly`), puis
    /// l'arène (`DrawArena`), dans cet ordre `[CRA][code lu ; CONFIRMÉ M6-c0 : relevé mis_pause]`.
    pub pause_draw: bool,
    /// La direction de la lampe 2 à ce tour, avant normalisation : place de notre Robo
    /// (`S + 0x70`) moins l'œil de notre caméra (`caméra + 0x14`), prise juste après le pas de
    /// la caméra, avant que notre Robo bouge (`SetLightToward`, `0x020E8F14`)
    /// `[CRA][CONFIRMÉ EXP-038]` (H-053). `None` tant que la caméra n'a pas fait de pas : la
    /// lampe garde la direction de la fiche de l'arène.
    pub lamp_two: Option<Vec3>,
    /// La longueur de l'animation de chaque genre d'effet (lue dans les fichiers par
    /// `hadron-assets` : [`Training::with_effect_lengths`]) ; par défaut, aucune : les images
    /// ne rebouclent pas.
    pub effect_lengths: EffectLengths,
    /// Le « mode » du combat (`[combat + 0x3C]`, recopié de la préparation du combat) : non nul,
    /// l'attaque chargée qui touche fait naître un `HIDAN` dans le carnet de l'adversaire
    /// (appel 7). Valeur relevée dans l'arène de test : 2 `[CRA][CONFIRMÉ EXP-046]` (ligne
    /// `#;combat` des onze scènes) ; non nulle dans tous les modes hors ligne (relevés : 2 à 7) ;
    /// le mode 0 est le jeu sans fil (`HudInit` n'y crée que l'icône Wi-Fi, `Hud + 0xA4`), hors
    /// projet (vérifié : code lu à 0x020275F0).
    pub combat_mode: i32,
}

/// Le « mode » du combat relevé dans l'arène de test (`[combat + 0x3C]` = 2, EXP-046).
pub const TRAINING_COMBAT_MODE: i32 = 2;

/// L'autre Robo, vu par les armes d'un Robo à son pas : les deux centres, la place de l'autre,
/// son rayon de touche (son `duel.target_radius`), et le monde des collisions. Les mêmes
/// fonctions servent aux deux Robos, rôles inversés (ADR-0014).
#[derive(Clone, Copy)]
struct Pair<'a> {
    own_center: Vec3,
    foe_center: Vec3,
    foe_position: Vec3,
    foe_radius: Fx32,
    world: &'a CollisionWorld,
}

/// Ce qu'un Robo demande à sa bombe et à son pod **pendant** son `UpdateRobo` : l'appel de la
/// bombe (`0x020EA8DC`), puis la fin de la salve, et les ordres du pod (la charge, la croix
/// gardée ou le lancer, EXP-030). Rend ce que la visée de la bombe regarde et la direction du
/// pod lancé, pour le chef d'orchestre.
#[allow(clippy::too_many_arguments)]
fn order_weapons(
    fought: &Fought,
    bomb: Option<&mut BombArm>,
    pod: Option<&mut PodArm>,
    mover: &mut Mover,
    params: &MoverParams,
    pair: Pair,
    air_body: bool,
    sounds: &mut Vec<RoboSound>,
) -> (Option<BombSight>, Option<Vec3>) {
    let mut sight = None;
    if let Some(arm) = bomb {
        arm.push = fought.cursor_push;
        let mut thrown = false;
        if let Some(call) = fought.bomb {
            let around = Surroundings {
                own: Sphere {
                    center: pair.own_center,
                    radius: arm.own_radius,
                },
                foe: Sphere {
                    center: pair.foe_center,
                    radius: pair.foe_radius,
                },
                foe_position: pair.foe_position,
                airborne: mover.walker.flag == 2,
                cursor_push: arm.push,
                cursor_speed: CURSOR_SPEED,
            };
            // Une salve finie salit la bombe (`SoilRobo` genre 3, EXP-062).
            thrown = arm
                .bomb
                .call(call, &arm.params, &around, pair.world, sounds);
            if thrown {
                mover.soiling.bomb += i32::from(arm.params.soil);
            }
            mover.after_bomb_call(call, &arm.bomb, &arm.params, params, air_body);
        }
        if fought.bomb_abort {
            arm.bomb.abort();
        }
        sight = Some(BombSight {
            cursor: arm.bomb.cursor,
            own_center: pair.own_center,
            foe_center: pair.foe_center,
            thrown,
        });
    }
    let mut pod_launch = None;
    if let Some(arm) = pod {
        match fought.pod {
            Some(PodOrder::Charge { restart }) => arm.pod.charge_step(restart, &arm.params),
            Some(PodOrder::Ready {
                cross,
                reset_charge,
            }) => arm.pod.ready(cross, reset_charge),
            Some(PodOrder::Launch { direction, air }) => {
                // Un lancer réussi salit le pod (`SoilRobo` genre 4, EXP-062).
                if arm
                    .pod
                    .launch(&arm.params, direction, air, pair.own_center, sounds)
                {
                    mover.soiling.pod += i32::from(arm.params.soil);
                }
                pod_launch = Some(direction);
            }
            None => {}
        }
        // Un coup pris à ce pas : la charge retombe à 0, après les ordres de la machine à
        // états (l'ouverture de la boîte vient après elle dans `UpdateRobo`).
        if fought.hit_taken {
            arm.pod.charge = 0;
        }
    }
    (sight, pod_launch)
}

/// Le pas de la bombe d'un Robo (`UpdateBomb`, après son pistolet), puis celui de son pod
/// (`UpdatePod`, après la bombe, EXP-028 relevé 2), avec les centres que son pistolet a lus.
/// `start` : le point de départ de la bombe posé d'après ce pas ; `boxes` : sa boîte aux
/// lettres, puis celle de l'autre Robo. Rend le halo de la bombe qui charge (charge, pas de
/// charge du bloc, point de départ).
fn step_weapons(
    bomb: Option<&mut BombArm>,
    pod: Option<&mut PodArm>,
    start: Vec3,
    airborne: bool,
    pair: Pair,
    [own, foe]: [&mut Mailbox; 2],
    sounds: &mut Vec<RoboSound>,
) -> Option<(u16, u16, Vec3)> {
    let mut glow = None;
    if let Some(arm) = bomb {
        arm.bomb.start = start;
        let around = Surroundings {
            own: Sphere {
                center: pair.own_center,
                radius: arm.own_radius,
            },
            foe: Sphere {
                center: pair.foe_center,
                radius: pair.foe_radius,
            },
            foe_position: pair.foe_position,
            airborne,
            cursor_push: arm.push,
            cursor_speed: CURSOR_SPEED,
        };
        let mut victims = Victims {
            attack: arm.attack,
            own: &mut *own,
            foe: &mut *foe,
        };
        if let Some(charge) = arm
            .bomb
            .step(&arm.params, &around, pair.world, &mut victims, sounds)
        {
            glow = Some((
                charge,
                arm.params.block(airborne).charge_steps,
                arm.bomb.start,
            ));
        }
    }
    if let Some(arm) = pod {
        let around = PodSurroundings {
            own: Sphere {
                center: pair.own_center,
                radius: arm.own_radius,
            },
            foe: Sphere {
                center: pair.foe_center,
                radius: pair.foe_radius,
            },
        };
        let mut victims = Victims {
            attack: arm.attack,
            own,
            foe,
        };
        arm.pod
            .step(&arm.params, &around, pair.world, &mut victims, sounds);
    }
    glow
}

impl Training {
    /// L'arène au départ, avec les réglages `params` pour notre Robo.
    pub fn new(params: MoverParams) -> Self {
        Self {
            camera: START_CAMERA,
            foe_camera: START_CAMERA,
            mover: Mover {
                // État de départ relevé (première ligne `X` de `walk_trace.log`).
                walker: Walker {
                    position: OUR_START,
                    velocity: Vec3::ZERO,
                    direction: START_DIRECTION,
                    speed: Fx32::ZERO,
                    flag: 1,
                    ground: Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO),
                },
                vertical: Vertical::on_floor(&params.jump),
                airdashes: params.airdash.count,
                airdash: None,
                orientation: Vec3::ZERO,
                shooting: None,
                bombing: None,
                podding: None,
                pausing: None,
                charging: None,
                halted_speed: None,
                cut_recovery: None,
                cut: Default::default(),
                down_flag: false,
                closed_flag: false,
                charge_flag: false,
                rush_flag: false,
                show_flags: 0,
                soiling: Default::default(),
                sounds: Default::default(),
                reaction: None,
                wall: Vec3::ZERO,
                blind_look: None,
                surface: crate::walk::Surface::default(),
            },
            params,
            terrain: None,
            pad: Pad::default(),
            target: TARGET_START,
            sees: true,
            steps: 0,
            armament: None,
            // Graine 0 : celle de l'arène de test (EXP-015, relevé de `combat_trace.lua`).
            rand: Rand::from_seed(0),
            aim: None,
            foe_center: None,
            // Au départ du combat : la garde, horloge 0, regard de départ (anim_film : à
            // l'image 4403, 14 pas plus tard, l'horloge vaut 14,0 et le regard (0, 0, 1)).
            animator: Animator::new(START_DIRECTION),
            poser: None,
            computed_aim: None,
            foe: None,
            health: Health::new(START_HP),
            start_hp: None,
            mailbox: Mailbox::default(),
            react: None,
            bout: Bout::new(true, 0),
            pause: PauseMenu::new(LAYOUT_FIGHT),
            mind: None,
            opening: 0,
            intro_camera: None,
            fight_steps: 0,
            time_limit: 0,
            game_mode: 0,
            demo_seconds: None,
            demo_live: false,
            centers: None,
            waypoints: None,
            heights: (AIM_HEIGHT, AIM_HEIGHT),
            frozen: None,
            drawn_frozen: None,
            state_frames: std::collections::BTreeMap::new(),
            bomb_start: None,
            fusion: None,
            hold_camera: false,
            camera_params: CAMERA_PARAMS,
            rear_view: true,
            keys: KeyConfig::default(),
            arena: ArenaMotion::default(),
            arena_gate: ArenaGate::Open,
            crate_hits: Vec::new(),
            deploying: [None; 2],
            before_push: None,
            effects: Default::default(),
            fresh_effects: Default::default(),
            sounds: Vec::new(),
            charge_glow: ChargeGlow::default(),
            glows: ChargeGlows::default(),
            jets: Jets::default(),
            translucent: [false; 2],
            charge_red: 0,
            glowing: None,
            paint: [Paint::START; 2],
            after_draw: [Colors::START; 5],
            dirt_colors: [crate::paint::START_COLOR; 5],
            soul_update: None,
            theatre: None,
            scene_fading: false,
            draw_only: false,
            scene_draw: false,
            pause_draw: false,
            lamp_two: None,
            effect_lengths: EffectLengths::default(),
            combat_mode: TRAINING_COMBAT_MODE,
        }
    }

    /// Les mêmes Robos, avec la longueur de l'animation de chaque genre d'effet
    /// (`hadron_assets::load_effect_lengths`).
    pub fn with_effect_lengths(mut self, lengths: EffectLengths) -> Self {
        self.effect_lengths = lengths;
        self
    }

    /// Les mêmes Robos, avec leurs hauteurs visées (la nôtre, celle de l'adversaire).
    pub fn with_heights(mut self, ours: Fx32, target: Fx32) -> Self {
        self.heights = (ours, target);
        self.sees = self.look();
        self
    }

    /// La même arène, notre Robo posé au bit près (points de visée calculés).
    pub fn with_poser(mut self, poser: Arc<Poser>) -> Self {
        self.poser = Some(poser);
        self
    }

    /// La même arène, notre Robo armé de son pistolet.
    pub fn with_gun(mut self, params: GunParams, duel: Duel) -> Self {
        self.armament = Some(Armament {
            gun: Gun::default(),
            params,
            duel,
            foe: Mailbox::default(),
            foe_hp: START_HP,
            bomb: None,
            pod: None,
            charge: None,
            air_charge: None,
        });
        self
    }

    /// La même arène, notre Robo armé (déjà) d'un pistolet et en plus de la bombe `params`
    /// (attaque à la bombe `attack`, rayon de touche de notre corps `own_radius`).
    pub fn with_bomb(mut self, params: BombParams, attack: i32, own_radius: Fx32) -> Self {
        let armament = self
            .armament
            .as_mut()
            .expect("la bombe va avec le pistolet");
        armament.bomb = Some(BombArm {
            bomb: Bomb::default(),
            params,
            attack,
            own_radius,
            push: Vec3::ZERO,
        });
        self
    }

    /// La même arène, notre Robo armé (déjà) d'un pistolet et en plus du pod `params` (attaque
    /// au pod `attack`, rayon de touche de notre corps `own_radius`) (EXP-030).
    pub fn with_pod(mut self, params: PodParams, attack: i32, own_radius: Fx32) -> Self {
        let armament = self.armament.as_mut().expect("le pod va avec le pistolet");
        armament.pod = Some(PodArm {
            pod: Pod::default(),
            params,
            attack,
            own_radius,
        });
        self
    }

    /// La Fusion pure de notre Robo et la saleté de ses pièces (EXP-032) : `hadron_assets::load_fusion`.
    pub fn with_fusion(mut self, fusion: Fusion) -> Self {
        self.fusion = Some(fusion);
        self
    }

    /// La couleur de saleté maximale de nos cinq fiches (corps, pistolet, bombe, pod, jambes :
    /// `hadron_assets::load_dirt_colors`), qui teinte nos pièces sales (EXP-051).
    pub fn with_dirt_colors(mut self, colors: [[u8; 3]; 5]) -> Self {
        self.dirt_colors = colors;
        self
    }

    /// Notre attaque chargée (X, EXP-031) : `hadron_assets::load_charge_params`.
    pub fn with_charge(mut self, params: ChargeParams) -> Self {
        let armament = self
            .armament
            .as_mut()
            .expect("l'attaque va avec le pistolet (le Robo armé)");
        armament.charge = Some(params);
        self
    }

    /// Notre attaque chargée en l'air (EXP-037) : `hadron_assets::load_air_charge_params`
    /// (`None` pour les corps qui n'en ont pas).
    pub fn with_air_charge(mut self, params: Option<ChargeParams>) -> Self {
        let armament = self
            .armament
            .as_mut()
            .expect("l'attaque va avec le pistolet (le Robo armé)");
        armament.air_charge = params;
        self
    }

    /// La même arène, avec un adversaire simulé (sans IA) à la place d'un adversaire posé.
    pub fn with_foe(self, params: FoeParams) -> Self {
        self.with_simulated(Foe::new(params))
    }

    /// La même arène, avec cet adversaire simulé (par exemple au départ d'un film).
    pub fn with_simulated(mut self, foe: Foe) -> Self {
        self.target = foe.mover.walker.position;
        self.foe = Some(foe);
        if let Some(armament) = &mut self.armament {
            // Sa boîte est ouverte au départ ; ensuite, c'est son pas qui en décide.
            armament.foe.open = 1;
        }
        self
    }

    /// La même arène, notre Robo touchable (boîte ouverte au départ, comme celle de
    /// l'adversaire).
    pub fn with_hits(mut self, react: ReactParams) -> Self {
        self.react = Some(react);
        self.mailbox.open = 1;
        self
    }

    /// Le combat jusqu'au bout : un Robo à 0 PV met fin au combat (EXP-023 : le drapeau
    /// « pas de KO » du garage baissé).
    pub fn with_ko(mut self) -> Self {
        self.bout.no_ko = false;
        self
    }

    /// Les PV de départ `[nous, l'adversaire]` ([`crate::handicap::start_hp`], EXP-033). Le PV max reste
    /// [`START_HP`] (jauge du HUD, remplissage du garage), comme dans le jeu.
    pub fn with_start_hp(mut self, [ours, theirs]: [i32; 2]) -> Self {
        self.start_hp = Some([ours, theirs]);
        self.with_hp([ours, theirs])
    }

    /// Les PV courants `[nous, l'adversaire]`, les PV de départ gardés.
    pub fn with_hp(mut self, [ours, theirs]: [i32; 2]) -> Self {
        self.health.hp = ours;
        self.set_foe_hp(theirs);
        self
    }

    /// Les mêmes Robos à d'autres places de départ : le nôtre en `ours`, l'adversaire posé
    /// en `target` (un adversaire simulé, ajouté ensuite, prend la sienne dans
    /// [`FoeParams::start`]). Notre hauteur suit (`vertical.y`, comme au départ d'un film) ;
    /// on reste « au sol » : une place en l'air retomberait au premier pas.
    pub fn placed(mut self, ours: Vec3, target: Vec3) -> Self {
        self.mover.walker.position = ours;
        self.mover.vertical.y = ours.y;
        self.target = target;
        self
    }

    /// La même arène, avec ses collisions (et la ligne de vue du départ).
    /// La même arène, avec tout ce qui y bouge (`Arena::motion` : décor animé et tapis en
    /// plus des blocs que [`Training::with_terrain`] trouve seul).
    ///
    /// Les pièces sont posées tout de suite à leur image 0 : un objet qui suit l'animation du
    /// décor a ses triangles dans son propre repère, et sa place vient de la courbe dès le
    /// départ (`stage033` : la plateforme `msh_obj9` à (0 ; 56,8 ; −100,9), EXP-036).
    /// Les repères de l'IA de l'arène (fiche `perform/stage`).
    pub fn with_waypoints(mut self, waypoints: Waypoints) -> Self {
        self.waypoints = Some(waypoints);
        self
    }

    /// Le dessin de l'arène de ce tour rafraîchit un repère de l'IA (`DrawArena`) ; à appeler à
    /// la fin de chaque tour, scènes et lancement compris.
    pub fn refresh_waypoints(&mut self) {
        if let (Some(waypoints), Some(terrain)) = (&mut self.waypoints, &self.terrain) {
            waypoints.refresh(&terrain.world);
        }
    }

    pub fn with_arena(mut self, motion: ArenaMotion) -> Self {
        self.arena = motion;
        if let Some(terrain) = &mut self.terrain {
            self.arena.unposed(&mut Arc::make_mut(terrain).world);
        }
        if let Some(foe) = &mut self.foe {
            self.arena
                .unposed(&mut Arc::make_mut(&mut foe.params.terrain).world);
        }
        self
    }

    pub fn with_terrain(mut self, terrain: Arc<Terrain>) -> Self {
        self.arena = ArenaMotion::new(&terrain.world);
        self.terrain = Some(terrain);
        self.sees = self.look();
        self
    }

    /// La ligne de vue (`0x020F4E9C`, ov2) `[CRA][CONFIRMÉ EXP-018]` : un segment **de notre
    /// point visé vers celui de l'adversaire** (positions + hauteurs visées `[Robo + 0x324]`)
    /// lancé contre l'arène des collisions ; s'il touche quelque chose, l'adversaire est
    /// caché. Sans arène : toujours vu.
    ///
    /// Image : on tend un fil entre les deux têtes ; s'il frotte un obstacle, on ne se voit
    /// pas. Le jeu fait ce calcul pour notre Robo (le plus petit `u16 [S + 0x1A]`), à la fin
    /// de son pas, quand l'adversaire n'a pas encore bougé (`watch_film` : 779 pas sur 779).
    pub fn look(&self) -> bool {
        let Some(terrain) = &self.terrain else {
            return true;
        };
        let lift = |height| Vec3::new(Fx32::ZERO, height, Fx32::ZERO);
        terrain
            .world
            .cast_ray(
                self.ours() + lift(self.heights.0),
                self.target + lift(self.heights.1),
            )
            .is_none()
    }

    /// La position de notre Robo.
    pub fn ours(&self) -> Vec3 {
        self.mover.walker.position
    }

    /// Le Robo `k` (0 : le nôtre, 1 : l'adversaire simulé) tel que la puce le dessine à ce
    /// tour : sa simulation, à la place de sa copie de dessin (`S + 0x88`) : la copie figée s'il
    /// en a une à dessiner (`drawn_frozen`), sinon la place d'avant la poussée du tour
    /// ([`Training::before_push`]) ; `None` pour un adversaire posé par un film (pas de Robo
    /// simulé). Le corps, les pièces, l'ombre et l'étiquette se posent sur cette place ; la
    /// simulation, la caméra du tour suivant et les relevés (`S + 0x70`) gardent la place
    /// poussée `[CRA][CONFIRMÉ EXP-046, EXP-068]`.
    pub fn drawn_mover(&self, k: usize) -> Option<Mover> {
        let mut mover = match k {
            0 => self.mover,
            _ => self.foe.as_ref()?.mover,
        };
        if let Some(before) = self.before_push {
            mover.walker.position = before[k.min(1)];
        }
        if let Some(frozen) = self.drawn_frozen_of(k) {
            mover.walker.position = frozen.position;
        }
        Some(mover)
    }

    /// L'animateur du Robo `k` tel que la puce le pose : avec l'image tenue de sa copie figée,
    /// s'il en a une à dessiner (`S + 0x6C`).
    pub fn drawn_animator(&self, k: usize) -> Option<Animator> {
        let mut animator = match k {
            0 => self.animator,
            _ => self.foe.as_ref()?.animator,
        };
        if let Some(frozen) = self.drawn_frozen_of(k) {
            animator.clock = frozen.frame;
            animator.restarted = false;
        }
        Some(animator)
    }

    /// La copie figée à dessiner du Robo `k`, s'il en a une.
    fn drawn_frozen_of(&self, k: usize) -> Option<FrozenDraw> {
        match k {
            0 => self.drawn_frozen,
            _ => self.foe.as_ref()?.drawn_frozen,
        }
    }

    /// Un pas de combat (≈ 1/29,91 s), dans l'ordre du jeu (EXP-017, relevé 15) : la caméra
    /// d'abord (elle cadre les positions de la fin du pas précédent), puis notre Robo, avec
    /// l'angle de caméra tout juste calculé et la lecture de manette faite à la fin du tour
    /// précédent. Si cette lecture a vu Select tout juste appuyé, la vue change **après** le
    /// pas de caméra : le pas suivant sera dans l'autre vue (EXP-017, relevé 20).
    pub fn step(&mut self) {
        self.step_with(self.pad);
    }

    /// La pendule du jeu (`Hud + 0x7C`) après les pas joués : sans limite, les pas (plafonnés à
    /// 999 s, `0x7512`) ; avec, `limite × 30` moins les pas.
    pub fn hud_clock(&self) -> i32 {
        const CLOCK_CAP: u32 = 0x7512;
        match self.time_limit {
            0 => self.fight_steps.min(CLOCK_CAP) as i32,
            limit => (limit * 30) as i32 - self.fight_steps as i32,
        }
    }

    /// Un tour de la boucle du combat, selon l'arbitre (EXP-023) ; rend `true` s'il a fait
    /// un pas.
    ///
    /// - combat : un pas avec la manette, puis le guetteur (KO, ou PV max au garage) ;
    /// - KO, tour pair : un pas avec des **manettes vides** (personne ne commande plus) ;
    /// - KO, tour impair : l'affichage seul (les PV négatifs ramenés à 0), puis la poussée ;
    /// - combat fini : rien.
    ///
    /// Dans le jeu, le fondu avance aussi pendant le combat (`0x020E68C8`), au repos.
    /// L'ouverture d'un combat sans lancement (l'arène de test) `[CRA][CONFIRMÉ EXP-062]`
    /// (`arena_test_ai_combat.log`) : `CombatMain` crée le gestionnaire des dés même sans cube,
    /// qui tire le type d'intro du canon (`RandNext(3)`, `0x020EEB3C` : la graine 0 devient
    /// `0x00269EC3`) ; les deux Robos partent en l'air de leur place (`S + 1` = 2) ; puis deux
    /// tours sans pas de combat ([`Training::tick`]) : `PhaseIntro` (phase 0 : la minuterie de
    /// l'intro, nulle sans le drapeau `0x80000` de la fiche de match, perd 1,0 à chaque tour ; sous
    /// 1, la phase finit, touches tenues ou non : un seul tour `[CRA][code lu ; CONFIRMÉ
    /// EXP-062]`, relevé sans touche tenue) et `PhaseDirectStart` (phase 2 : `S + 2` = 3, phase
    /// 5). Pendant ces deux
    /// tours et au premier pas, la caméra suit le trajet de l'intro de l'arène (mode 1 :
    /// `UpdateCameras` des deux gestionnaires, avec les modes qu'ils laissent), puis le combat
    /// (mode 4) `[CRA][CONFIRMÉ EXP-062]` (lignes `C` et `E` du relevé).
    ///
    /// Le combat sort du noir, comme le vrai combat : `CombatMain` lance le fondu
    /// ([`Fade::FIGHT_START`]) avant sa boucle, pour tout combat ; `PhaseIntro` le fait avancer,
    /// pas `PhaseDirectStart` `[CRA][code lu ; CONFIRMÉ EXP-068]` (captures des démos).
    pub fn open_without_launch(&mut self, intro: Option<Arc<IntroPath>>) {
        self.bout.fade = Fade::FIGHT_START;
        // Comme après un lancement, le premier pas de la phase 5 ne fait pas compter les pièces
        // de l'arène `[CRA][CONFIRMÉ EXP-068]` (démo 2, `stage022` : le sable animé d'une image
        // d'avance sinon, 2 661 captures du haut différentes contre 168).
        self.arena_gate = ArenaGate::OpensNextTurn;
        self.intro_camera = intro.map(|path| (path, 3));
        self.rand.draw(3);
        // Aucun pas n'a encore choisi leur état d'animation : 0 jusqu'au premier pas.
        self.mover.walker.flag = 2;
        self.mover.vertical.airborne = true;
        self.animator.state = 0;
        if let Some(foe) = &mut self.foe {
            foe.mover.walker.flag = 2;
            foe.mover.vertical.airborne = true;
            foe.animator.state = 0;
        }
        // L'adversaire n'est pas encore « en vue » (`S + 0` = 0) : la fin du premier pas le dira
        // `[CRA][CONFIRMÉ EXP-074 : notes_movies]`.
        self.sees = false;
        self.opening = 2;
    }

    pub fn tick(&mut self) -> bool {
        // Pas encore de poussée à ce tour (un tour de scène n'en fait pas).
        self.before_push = None;
        // Un tour sans pas (scène, affichage du KO) ne garde pas les sons du tour d'avant.
        self.sounds.clear();
        // Les effets nés dans les pistolets au tour d'avant rejoignent leurs carnets : un tour
        // de dessin seul (ralenti du KO) les dessine aussi, comme le jeu.
        self.settle_effects();
        self.theatre = None;
        self.scene_fading = false;
        self.draw_only = false;
        self.scene_draw = false;
        self.pause_draw = false;
        // Un tour d'ouverture (sans lancement) : pas de pas ; l'esprit de l'adversaire pense
        // en visée du canon (ses Robos à l'état 0 : `AiLauncherAimPad`, la case gardée n'y sert
        // à rien, seuls ses tirages comptent), le dessin de l'arène rafraîchit un repère.
        let held_before = self.mind.as_ref().map(|m| (m.brain.last_pad, m.our_held));
        let aim = |t: &mut Self| {
            let launcher = crate::launch::Launcher::new([Fx32::ZERO; 2]);
            let aim = crate::ai::Situation::Cannon {
                launcher: &launcher,
                player: 1,
                world: None,
                other_held: Buttons::NONE,
            };
            t.mind_step(None, aim);
        };
        // La démo coupée à un tour d'ouverture : l'esprit pense comme à ce tour, puis la phase
        // `0xC` prend le tour (plus d'ouverture) `[CRA][code lu ; CONFIRMÉ M6-c0 : relevé
        // demo_cut, A lu avant le tour 1 ou 2 : la démo coupée à ce tour]`.
        let opening_cut = self.opening > 0 && self.demo_seconds.is_some() && self.demo_live;
        if opening_cut {
            self.opening = 0;
            aim(self);
        }
        if self.opening > 0 {
            self.opening -= 1;
            // Le premier tour, `PhaseIntro`, fait avancer le fondu d'entrée.
            if self.opening == 1 {
                self.bout.fade.advance();
                // `SEQ_BATTLESTART`, juste avant le premier tour (`0x020E63BC`, sauf modes 2 et
                // 9) `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé du son de free_custom]`.
                // L'essai de tir (mode 2) et les démos (mode 9), sans cette musique, gardent ici le mode
                // 0 ; seul le combat libre de la borne (mode 7) s'ouvre sans lancement avec un mode posé.
                if self.game_mode != 0 {
                    self.sounds
                        .push(SoundRequest::Music(crate::sound::Music::BattleStart));
                }
            } else {
                // Le second, `PhaseDirectStart`, lance la musique de l'arène (`PlaySoundA` de la
                // fiche d'arène + 0x70, `0x020E854C`) `[CRA][code lu]`.
                self.sounds
                    .push(SoundRequest::Music(crate::sound::Music::Arena));
            }
            aim(self);
            self.camera_step();
            // (Les centres ne sont connus ici que dans un film de combo : `Demo::combo`.)
            self.push_robos();
            self.bout.end_tick();
            self.refresh_waypoints();
            return true;
        }
        let turn = self.bout.turn();
        // L'esprit de l'adversaire pense avant les pas (`AiBrainsStep`), à chaque tour de la
        // boucle : scène de la Fusion pure et ralenti du KO compris (EXP-032).
        // Les boutons du dernier pas de chaque Robo (`S + 0x20`), que l'esprit relit : un tour
        // sans pas (pause, départ, scène de la Fusion pure) ne les récrit pas (EXP-064, tour 848
        // du film de la pause ; EXP-068, démo 1 : à terre pendant notre scène, il tire à chaque
        // tour, son A du tour d'avant oublié).
        if turn != Turn::Over && !opening_cut {
            self.mind_step(None, crate::ai::Situation::Fighting);
        }
        // La démo coupée par une vraie touche (`CombatMain`, après `AiBrainsStep`, avant
        // l'aiguillage des phases, à chaque tour) : la phase `0xC` et son fondu, sauf si elle y
        // est déjà (la phase `0xD` du temps écoulé, elle, cède) ; `0xB` rangé à la fin du fondu
        // `[CRA][code lu]`.
        // Les deux tours d'ouverture aussi (plus haut, `opening_cut`) `[CRA][CONFIRMÉ M6-c0 :
        // relevé demo_cut]` ; une touche d'une image pendant le chargement qui suit le tour 2 (11
        // images) est perdue : un retard de la console, non imité.
        let turn = if self.demo_seconds.is_some()
            && self.demo_live
            && !matches!(turn, Turn::Over)
            && self.bout.phase != (Phase::Leaving { result: 0xB })
        {
            self.bout.phase = Phase::Leaving { result: 0xB };
            self.bout.fade = Fade::LEAVE;
            Turn::Leaving
        } else {
            turn
        };
        if matches!(
            turn,
            Turn::Pause | Turn::Leaving | Turn::Scene | Turn::KoDisplay
        ) && let (Some(mind), Some((last_pad, our_held))) = (&mut self.mind, held_before)
        {
            mind.brain.last_pad = last_pad;
            mind.our_held = our_held;
        }
        // Le pas du ralenti du KO se fait avec des manettes vides : c'est ce que l'esprit
        // relira au tour suivant (à terre, son tirage de A n'est plus sauté) `[CRA][code lu ;
        // CONFIRMÉ EXP-071 : un tirage par tour pendant tout le KO de la récompense]`.
        if matches!(turn, Turn::KoStep | Turn::TimeUpStep)
            && let Some(mind) = &mut self.mind
        {
            mind.brain.last_pad = Buttons::NONE;
            mind.our_held = Buttons::NONE;
        }
        match turn {
            Turn::Over => return false,
            Turn::Fight => {
                let fade_done = self.bout.fade.advance();
                self.step();
                self.fight_steps += 1;
                let (mut ours, mut theirs) = (self.health.hp, self.foe_hp());
                self.bout.watch([&mut ours, &mut theirs], START_HP);
                // Le KO déclaré à ce tour : la musique s'éteint (`0x020E6A0C`, EXP-057).
                if matches!(self.bout.phase, Phase::Ko { .. }) {
                    self.sounds.push(SoundRequest::Music(Music::Stop {
                        fade: KO_MUSIC_FADE,
                    }));
                }
                self.health.hp = ours;
                self.set_foe_hp(theirs);
                // La démo de l'écran-titre, après le guetteur : quand la pendule passe sous
                // `|limite − durée| × 30`, le fondu de fin (phase `0xD`, `FusionFadeStart(0x1000,
                // 3)`), qui range 0xC à sa fin (`PhaseHandlerDrawOnly`) `[CRA][code lu ;
                // CONFIRMÉ EXP-068]` (1 201 pas pour 40 s, 1 351 pour 45 s, puis 16 tours).
                if let Some(seconds) = self.demo_seconds
                    && self.bout.phase == Phase::Fight
                    && self.hud_clock() < (self.time_limit as i32 - seconds as i32).abs() * 30
                {
                    self.bout.phase = Phase::Leaving { result: 0xC };
                    self.bout.fade = Fade::LEAVE;
                }
                // La pendule tombée à 0 (après le guetteur, `0x020E6A34`) : en mode 6 (le
                // rêve), le fondu de sortie (phase 0xE, `FusionFadeStart(0x1000, 3)`), qui range 3
                // (perdu) à sa fin (`PhaseHandlerDrawOnly`), et la musique éteinte
                // (`SoundBgmStop(0x20)`) `[CRA][code lu ; CONFIRMÉ EXP-073]` (le rêve tenu
                // 30 s : 900 pas, puis 16 tours de fondu).
                if self.game_mode == 6
                    && self.time_limit != 0
                    && self.bout.phase == Phase::Fight
                    && self.hud_clock() <= 0
                {
                    self.bout.phase = Phase::Leaving { result: 3 };
                    self.bout.fade = Fade::LEAVE;
                    self.sounds.push(SoundRequest::Music(Music::Stop {
                        fade: KO_MUSIC_FADE,
                    }));
                }
                // Hors du mode 6, la pendule à 0 : « TIME UP » (phase 7), le fondu du KO
                // préparé, la musique éteinte `[CRA][code lu ; CONFIRMÉ EXP-073 : mis_time_up]`.
                if self.game_mode != 6
                    && self.time_limit != 0
                    && self.bout.phase == Phase::Fight
                    && self.hud_clock() <= 0
                {
                    self.bout.time_up();
                    self.sounds.push(SoundRequest::Music(Music::Stop {
                        fade: KO_MUSIC_FADE,
                    }));
                }
                // Après le pas et le guetteur, fondu fini : Start de notre joueur ouvre le menu
                // de pause (`CombatCheckPauseStart`, avant la scène de la Fusion pure) ; il
                // coupe l'alerte des dernières secondes (EXP-064).
                if self.bout.phase == Phase::Fight
                    && fade_done
                    && self.pad.pressed.contains(Buttons::START)
                {
                    // Le mode du match décide (`HudSetLayoutFromMode`) ; sans mode posé (0),
                    // un combat sans KO est l'entraînement du Garage (mode 2 du jeu). Le combat
                    // libre de la borne (mode 7) interdit le KO lui aussi, mais a sa page à
                    // quatre lignes `[CRA][CONFIRMÉ EXP-073]`.
                    let layout = match (self.game_mode, self.bout.no_ko) {
                        (0, true) => LAYOUT_TRAINING,
                        (mode, _) => crate::pause::layout_of_mode(mode),
                    };
                    self.pause = PauseMenu::new(layout);
                    self.pause.open(&mut self.sounds);
                    self.bout.phase = Phase::Pause;
                    self.sounds.push(ALERT_STOP);
                }
                // Après le pas : la scène de la Fusion pure de l'un ou l'autre Robo, si le fondu
                // est fini (EXP-032). Sans Fusion pure, une jauge au repos.
                let mut idle = [Soul::default(); 2];
                let [our_idle, their_idle] = &mut idle;
                let foe_fusion = self.foe.as_mut().and_then(|f| f.fusion.as_mut());
                let souls = [
                    self.fusion.as_mut().map_or(our_idle, |f| &mut f.soul),
                    foe_fusion.map_or(their_idle, |f| &mut f.soul),
                ];
                if let Some(robo) = self.bout.try_scene(souls) {
                    if let Some(fusion) = self.fusion_of(robo) {
                        fusion.stage = Some(Stage::start(robo));
                    }
                    // L'alerte des dernières secondes coupée (`0x020E6D2C`, EXP-057).
                    self.sounds.push(SoundRequest::StageStop {
                        sound: StageSound::AlertTime,
                        fade: 0,
                    });
                }
            }
            Turn::Scene => {
                self.scene_draw = true;
                // Le combat est gelé : un tour de scène, aucun pas (EXP-032, relevé 5) ; tant
                // que le fondu au noir n'est pas fini, notre caméra fait encore son pas
                // (relevé 6).
                let robo = match self.bout.phase {
                    Phase::Scene { robo } => robo,
                    _ => 0,
                };
                let (fusion, poser, height) = match robo {
                    0 => (self.fusion.as_mut(), self.poser.as_deref(), self.heights.0),
                    _ => match &mut self.foe {
                        Some(foe) => (
                            foe.fusion.as_mut(),
                            Some(&*foe.params.poser),
                            self.heights.1,
                        ),
                        None => (None, None, self.heights.1),
                    },
                };
                let scene = match fusion {
                    Some(fusion) => {
                        let turn = fusion.soul.scene_turn;
                        let scene = self.bout.scene_turn(&mut fusion.soul);
                        // Tour 31 : la dorure, et `SE_SOULBOOST1` sur le pupitre **de l'autre**
                        // Robo (`0x020E57EC`).
                        if scene != SceneTurn::Fading
                            && turn == SOUL_BOOST_TURN
                            && let Some(stage) = &fusion.stage
                        {
                            request_sounds(
                                &mut self.sounds,
                                1 - stage.robo,
                                [RoboSound::SoulBoost],
                            );
                        }
                        if scene != SceneTurn::Fading {
                            stage_turn(fusion, poser, turn, height);
                            self.theatre = fusion.stage.filter(|s| s.shown.is_some());
                        }
                        self.scene_fading = scene == SceneTurn::Fading;
                        if scene == SceneTurn::Ended {
                            fusion.stage = None;
                            fusion.scenes += 1;
                        }
                        scene
                    }
                    None => {
                        self.bout.phase = Phase::Fight;
                        SceneTurn::Ended
                    }
                };
                if scene == SceneTurn::Fading {
                    self.camera_step();
                }
            }
            Turn::Pause => {
                // `PhasePause` : le menu lit nos touches ; Continue ramène au combat, Quit part
                // en fondu au noir (`FusionFadeStart(…, 0x1000, 3)`). Le dessin passe par
                // `CombatDrawOnly`, sans `ArenaAnimStep` `[CRA][code lu ; CONFIRMÉ EXP-073 :
                // captures de free_custom, la balle sur le polygone translucide n° 0]`.
                self.draw_only = true;
                self.pause_draw = true;
                match self.pause.step(self.raw_pad(), &mut self.sounds) {
                    Some(0 | 2) => self.bout.phase = Phase::Fight,
                    Some(choice) => {
                        // *Back to Customization* (3) et *Back to Stage Selection* (4), les
                        // phases 0xA et 0xB, rangent 10 et 9 ; *Quit* 8 `[CRA][code lu ; CONFIRMÉ
                        // EXP-073 : juges kiosk::, kiosk_flow]`. Les autres mises en page n'ont
                        // pas d'autre choix (`pause::layout_of_mode`).
                        let result = match choice {
                            3 => 10,
                            4 => 9,
                            _ => 8,
                        };
                        self.bout.phase = Phase::Leaving { result };
                        self.bout.fade = Fade::LEAVE;
                    }
                    None => {}
                }
            }
            Turn::Leaving => {
                // `PhaseHandlerDrawOnly` : la caméra, le fondu, le dessin par `CombatDrawOnly` ;
                // à sa fin, le combat est quitté.
                // Le cran des horloges du décor, pris une fois (`draw_without_step`) ; la pause
                // et la scène de la Fusion pure, elles, dessinent l'arène sans l'avancer
                // (`PhasePause`, `FusionScene`) : le client y montre le cran du jeu sans le
                // garder (`software.rs`, `ahead`) `[CRA][code lu]`.
                self.draw_only = true;
                self.arena.draw_without_step();
                self.camera_step();
                if self.bout.fade.advance()
                    && let Phase::Leaving { result } = self.bout.phase
                {
                    self.bout.phase = Phase::Left { result };
                }
                self.push_robos();
            }
            Turn::KoStep => {
                self.step_with(Pad::default());
                // Chaque tour du KO commence par couper l'alerte (`0x020E6E74`), avant le pas.
                self.sounds.insert(0, ALERT_STOP);
                self.bout.after_ko([self.health.hp, self.foe_hp()]);
            }
            Turn::TimeUpStep => {
                // `PhaseTimeUp` : un pas sans touches à chaque tour, puis le compteur ; une
                // mission (mode 4) est perdue quels que soient les PV.
                self.step_with(Pad::default());
                self.sounds.insert(0, ALERT_STOP);
                self.bout
                    .after_time_up([self.health.hp, self.foe_hp()], self.game_mode == 4);
            }
            Turn::KoDisplay => {
                self.draw_only = true;
                if !self.arena.is_still() {
                    self.take_crate_hits();
                }
                self.sounds.push(ALERT_STOP);
                let mut theirs = self.foe_hp();
                clamp_shown(&mut self.health.hp);
                clamp_shown(&mut theirs);
                self.set_foe_hp(theirs);
                self.bout.after_ko([self.health.hp, theirs]);
                self.push_robos();
            }
        }
        // L'effet de fond du menu de pause avance à la fin de chaque tour (`HudDraw`).
        self.pause.end_tick();
        self.bout.end_tick();
        self.refresh_waypoints();
        matches!(turn, Turn::Fight | Turn::KoStep | Turn::TimeUpStep)
    }

    /// Ce que le jeu retient du combat pour le juger (`crate::rewards::Fight`) : nos PV
    /// sur 1 000 (PV de départ = PV max, ceux du garage), la durée en pas de combat, notre
    /// meilleur combo (celui que l'adversaire a subi : `Combo::best`, `info + 0x20`).
    pub fn fight_record(&self) -> crate::rewards::Fight {
        crate::rewards::Fight {
            hp_1000: crate::rewards::hp_on_1000(self.health.hp.max(0), START_HP),
            duration: self.fight_steps as i32,
            best_combo: self.foe.as_ref().map_or(0, |foe| foe.health.combo.best),
            parts: 0,
            illegal: false,
        }
    }

    /// Les PV de l'adversaire : ceux du Robo simulé, sinon ceux comptés par notre pistolet.
    pub fn foe_hp(&self) -> i32 {
        match (&self.foe, &self.armament) {
            (Some(foe), _) => foe.health.hp,
            (None, Some(armament)) => armament.foe_hp,
            (None, None) => START_HP,
        }
    }

    /// Le centre (`[objet + 4]`) du Robo `i` (0 : le nôtre), posé par l'arbitre du lancement
    /// avant les pas du tour : celui qu'il a laissé à la fin du tour d'avant (le pas dans le dé
    /// vient après notre pistolet), que visent nos armes à ce tour `[CRA][CONFIRMÉ EXP-062]`
    /// (scène `charge` : nos balles vers l'adversaire dans son dé).
    pub(crate) fn set_center(&mut self, i: usize, center: Vec3) {
        let (ours, theirs) = self.centers.unwrap_or((self.ours(), self.target));
        self.centers = Some(if i == 0 {
            (center, theirs)
        } else {
            (ours, center)
        });
    }

    fn set_foe_hp(&mut self, hp: i32) {
        if let Some(foe) = &mut self.foe {
            foe.health.hp = hp;
        }
        if let Some(armament) = &mut self.armament {
            armament.foe_hp = hp;
        }
    }

    /// Un pas avec cette manette (celle de la dernière lecture, ou une manette vide pendant
    /// le KO).
    /// Les effets nés dans les pistolets au tour d'avant ([`Training::fresh_effects`]) entrent
    /// dans le carnet de leur Robo, en tête, dans l'ordre de leurs naissances (une naissance
    /// échoue si les 15 nœuds sont pris) `[CRA][code lu : RoboEffectSpawn]`.
    fn settle_effects(&mut self) {
        for (book, fresh) in self.effects.iter_mut().zip(&mut self.fresh_effects) {
            for birth in fresh.drain(..) {
                book.spawn(birth.kind, birth.position, 0x1000);
            }
        }
    }

    fn step_with(&mut self, pad: Pad) {
        self.before_push = None;
        self.sounds.clear();
        self.settle_effects();
        self.step_arena();
        self.camera_step();
        if self.rear_view && pad.pressed.contains(Buttons::SELECT) {
            self.camera.toggle_view();
        }
        // Notre Robo encore dans son dé (lancement) : pas de pas pour lui ; l'adversaire déjà
        // sorti se bat, et vise le centre de notre corps dans le dé.
        if let Some(our_center) = self.deploying[0] {
            let sight = self.look();
            self.foe_turn(our_center, sight);
            self.sees = sight;
            // Les centres de ce pas, comme à la fin d'un pas normal : ses ordres au pod et à la
            // bombe du pas suivant partent de son centre de ce pas-ci (EXP-062 : un pod lancé
            // pendant notre déploiement partait d'un centre périmé, 12,9 plus bas).
            let their_center = self
                .foe_center
                .or(self.deploying[1])
                .or_else(|| self.foe.as_ref().and_then(Foe::center))
                .unwrap_or(self.target);
            self.centers = Some((our_center, their_center));
            self.touch_arena();
            self.steps += 1;
            return;
        }
        // Notre Robo ; s'il est armé, il peut donner un ordre à son pistolet ; s'il est
        // touchable, il ouvre sa boîte aux lettres pendant son pas (comme l'adversaire).
        // Adversaire caché : un airdash sans croix garde le regard (EXP-025).
        self.mover.blind_look = (!self.sees).then_some(self.animator.look);
        let before = self.mover;
        let from_front = self.health.from_front;
        let shake = self.health.shake;
        let mut facing = None;
        let mut fought = None;
        // Les centres du pas précédent (`[objet + 4]` des deux Robos), comme la bombe et le pod.
        let (own_center, foe_center) = self.centers.unwrap_or((self.ours(), self.target));
        let foe_guarded = self.foe.as_ref().is_some_and(|f| f.health.guard != 0);
        let order = match (&self.terrain, &mut self.armament, &self.react) {
            (Some(terrain), Some(armament), react) => {
                // On découpe l'armement : pistolet, bombe et pod prêtés en lecture, la boîte
                // aux lettres de l'adversaire en écriture (l'attaque chargée y dépose son coup).
                let Armament {
                    gun,
                    params: gun_params,
                    duel,
                    foe,
                    bomb,
                    pod,
                    charge,
                    air_charge,
                    ..
                } = armament;
                let bomb = bomb.as_ref().map(|b| (&b.bomb, &b.params));
                let pod = pod.as_ref().map(|p| (&p.pod, &p.params));
                let charge = charge.as_ref().map(|params| ChargeInput {
                    params,
                    air_params: air_charge.as_ref(),
                    center: own_center,
                    foe_sphere: Sphere {
                        center: foe_center,
                        radius: duel.target_radius,
                    },
                    sees_foe: self.sees,
                    foe_guarded,
                    foe_mail: foe,
                });
                // Touchable : il ouvre aussi sa boîte aux lettres pendant son pas.
                let mail_look = self
                    .animator
                    .look_before_mail(&self.mover, self.target, self.sees);
                let done = match react {
                    Some(react) => self.mover.step_fighting(
                        pad,
                        self.camera.angle,
                        self.target,
                        &self.params,
                        terrain,
                        Some((&*gun, &*gun_params)),
                        bomb,
                        pod,
                        Hits {
                            mailbox: &mut self.mailbox,
                            health: &mut self.health,
                            params: react,
                            look: mail_look.0,
                            moving_look: mail_look.1,
                            sees: self.sees,
                            rules: self.bout.rules(),
                            auto_shield: auto_fusing(self.fusion.as_ref())
                                && !auto_fusing(self.foe.as_ref().and_then(|f| f.fusion.as_ref())),
                        },
                        charge,
                    ),
                    None => self.mover.step_armed(
                        pad,
                        self.camera.angle,
                        self.target,
                        &self.params,
                        terrain,
                        (&*gun, &*gun_params),
                        bomb,
                        pod,
                        charge,
                    ),
                };
                facing = done.facing;
                fought = Some(done);
                done.order
            }
            (Some(terrain), None, _) => {
                self.mover
                    .step_in(pad, self.camera.angle, self.target, &self.params, terrain);
                None
            }
            (None, _, _) => {
                self.mover
                    .step(pad, self.camera.angle, self.target, &self.params);
                None
            }
        };
        // Les effets nés pendant notre `UpdateRobo`, avant la mise à jour de notre carnet : ils
        // sont dessinés dès ce tour (EXP-046, `docs/re/systems/effects.md` §2). Dans l'ordre du
        // jeu : la ruée de l'attaque chargée (sa touche, appel 7, va dans le carnet **de
        // l'adversaire**, à son centre ; sa trace, appel 8, à nos pieds), puis la boîte aux
        // lettres (nos balles éteintes, appel 11), puis le glissement (le choc contre le
        // contour, appel 10, dans la case `KABE_HIT`).
        // Des balles éteintes à ce pas : `SE_OVERLOAD`, une fois (plus bas, à sa place).
        let mut quenched = false;
        if let Some(fought) = fought {
            if fought.charge_hit && self.combat_mode != 0 {
                self.effects[1].spawn(EffectKind::Hit, foe_center, 0x1000);
            }
            if let Some(feet) = fought.charge_trail {
                self.effects[0].spawn(EffectKind::GunWallHit, feet, 0x1000);
            }
            if fought.quench
                && let Some(armament) = &mut self.armament
            {
                // Avant l'ordre d'annulation (`0x020F886C`), donné plus bas au pistolet.
                let places = armament.gun.quench(&armament.params);
                quenched = !places.is_empty();
                for place in places {
                    self.effects[0].spawn(EffectKind::Overload, place, 0x1000);
                }
            }
        }
        if let Some((place, direction)) = self.mover.surface.wall_hit {
            self.effects[0].spawn_wall(place, direction);
        }
        // Nos réacteurs, vers la fin de notre `UpdateRobo` (`0x020F98E4`, EXP-050).
        self.jets.step(fought.is_some_and(|f| f.jets));
        // Les sons du lancer de la bombe et du pod (`BombCall`, `LaunchPod`, appelés depuis
        // notre `UpdateRobo`), ajoutés après ceux de sa machine à états (EXP-057).
        let mut launch_sounds = Vec::new();
        // L'appel de la bombe et les ordres du pod, faits pendant le pas du Robo (EXP-028,
        // EXP-030), depuis les centres du pas précédent.
        let empty = CollisionWorld::default();
        let (own_center, foe_center) = self.centers.unwrap_or((self.ours(), self.target));
        let (sight, pod_launch) = match (fought, &mut self.armament) {
            (Some(fought), Some(armament)) => order_weapons(
                &fought,
                armament.bomb.as_mut(),
                armament.pod.as_mut(),
                &mut self.mover,
                &self.params,
                Pair {
                    own_center,
                    foe_center,
                    foe_position: self.target,
                    foe_radius: armament.duel.target_radius,
                    world: self.terrain.as_ref().map_or(&empty, |t| &t.world),
                },
                armament.air_charge.is_some(),
                &mut launch_sounds,
            ),
            _ => (None, None),
        };
        // La Fusion pure, à la fin d'`UpdateRobo` (EXP-032) : après l'appel de la bombe et les
        // ordres du pod (faits par sa machine à états, comme chez l'adversaire), avant les pas
        // du pistolet, de la bombe et du pod, qui lisent les multiplicateurs.
        // Un tir qui part salit notre pistolet (`GunOrder`, appelé par `UpdateRobo`, EXP-062).
        if let (Some(order), Some(armament)) = (order, &self.armament) {
            self.mover.soiling.gun += i32::from(armament.gun.soil_of(order, &armament.params));
        }
        let soul_ended = self.fuse(fought.is_some_and(|f| f.soul));
        // Le chef d'orchestre, à la fin d'`UpdateRobo` : il lit la vue de ce pas et le
        // pistolet tel qu'il est avant son propre pas.
        let ctx = Context {
            bomb: sight,
            pod_launch,
            // Sans réaction (Robo intouchable), jamais de DOWN : la valeur ne sert pas.
            lava_span: self.react.map_or(0, |r| r.long_down_time),
            sees: self.sees,
            target: self.target,
            max_speed: self.params.walk.max_speed,
            airdash_prep: self.params.airdash.prep_steps,
            gun: self.armament.as_ref().map(|a| (&a.gun, &a.params)),
            from_front,
            shake,
            facing,
            eye: self
                .poser
                .as_ref()
                .map_or(EYE_OFFSET, |p| Vec3::from_raw(p.rig.eye_offset)),
            // L'adversaire passe après nous : il est tel que son pas d'avant l'a laissé.
            other_shooting: self
                .foe
                .as_ref()
                .is_some_and(|f| f.mover.shooting.is_some()),
        };
        self.animator.step(&before, &self.mover, &ctx);
        // Un sursaut de ce pas : de face ou de dos selon le regard de ce pas (`Fought::flinch_recoil`).
        if let Some(recoil) = fought.and_then(|f| f.flinch_recoil) {
            self.health.from_front = self.animator.look.dot(recoil) < Fx32::ZERO;
        }
        // Les sons de notre `UpdateRobo` ; puis celui de la touche de l'attaque chargée, sur le
        // pupitre **de l'adversaire**, avec son éclat (`0x020F7A64`).
        request_sounds(
            &mut self.sounds,
            0,
            robo_sounds(self.mover.sounds, self.animator.footstep),
        );
        request_sounds(&mut self.sounds, 0, launch_sounds);
        if fought.is_some_and(|f| f.charge_hit) && self.combat_mode != 0 {
            request_sounds(&mut self.sounds, 1, [RoboSound::Body4]);
        }
        // Les balles éteintes, une fois s'il y en a eu (`GunQuenchBullets`, `0x020FC0C4`,
        // appelée depuis la boîte aux lettres) ; puis la fin de la Fusion pure
        // (`SoulUpdate`, appelée tout à la fin d'`UpdateRobo`, `0x02101A5C`).
        if quenched {
            request_sounds(&mut self.sounds, 0, [RoboSound::Overload]);
        }
        if soul_ended {
            request_sounds(&mut self.sounds, 0, [RoboSound::Overload]);
        }
        // Un coup de lave déposé ce pas : sa direction est celle que `Mover` a rangée (le
        // vecteur `sp + 0x148`, `Mover::lava_direction`, EXP-049), ou, ce vecteur nul, le
        // regard de fin de pas, que le chef d'orchestre vient de calculer (EXP-052).
        if fought.is_some_and(|f| f.lava_takes_end_look) {
            self.mailbox.direction = self.animator.look;
        }
        // Les points de secours (approchés) ; le point visé est le centre de l'adversaire
        // simulé tel que son dernier pas l'a laissé (`S₂ + 0x308`, EXP-021, relevé 2), il
        // n'est approché que pour un adversaire posé de l'extérieur.
        let mut fallback = approximate_aim(self.ours(), self.target, self.heights.1);
        // Au tour de sa sortie du dé, son centre laissé par l'arbitre (celui du dé au tour
        // d'avant, `Crew::release`), et non celui de sa nouvelle pose (scène `charge`).
        if let Some(center) = self.deploying[1]
            .or(self.centers.map(|c| c.1))
            .or_else(|| self.foe.as_ref().and_then(Foe::center))
        {
            fallback.target = center;
        }
        // La pose : bout du canon et centre de notre corps, peut-être depuis la copie figée
        // ([`freeze_step`]).
        let blinded = self.params.airdash.frozen_rush;
        let charge_now = self.mover.charging.or(before.charging);
        // La fiche de l'attaque en cours : celle du corps, ou celle de l'attaque en l'air.
        let sheet = self.armament.as_ref().and_then(|a| match charge_now {
            Some(c) if c.air => a.air_charge,
            _ => a.charge,
        });
        let (frozen, held, charge_freeze) = freeze_step(
            &before,
            &self.mover,
            &self.animator,
            blinded,
            sheet,
            &mut self.frozen,
            &self.state_frames,
        );
        self.drawn_frozen = frozen;
        self.computed_aim = self.poser.as_ref().and_then(|poser| {
            let (muzzle, own_center) = match frozen {
                Some(f) => poser.frozen_aim_points(&self.animator, &self.mover, f)?,
                None => poser.aim_points(&self.animator, &self.mover)?,
            };
            Some(Aim {
                muzzle,
                own_center,
                ..fallback
            })
        });
        // Le point de départ de la bombe, posé par le même dessin (case 30).
        let computed_start = self
            .poser
            .as_ref()
            .and_then(|poser| poser.bomb_start(&self.animator, &self.mover, frozen));
        // La lueur de l'attaque chargée (`0x020F9AE0`–`0x020F9B0C`) : sous-état 8 et bit de la
        // phase dans `body + 0x270` (EXP-049).
        self.glowing = None;
        if let (Some(charge), Some(params)) = (self.mover.charging, sheet)
            && params.glows(charge.phase)
        {
            self.charge_red = (self.charge_red + 1).min(31);
            self.glowing = Some(self.charge_red as u16);
        }
        // Juste avant notre dessin : à moitié transparent ou non (EXP-048).
        self.translucent[0] = robo_translucent(&self.mover, blinded, charge_freeze, &self.health);
        // Et sa peinture (EXP-051).
        self.paint_ours();
        if !held && let Some(frame) = self.poser.as_ref().and_then(|p| p.frame(&self.animator)) {
            self.state_frames.insert(self.animator.state, frame);
        }
        // La ligne de vue (`0x020F4E9C`) : calculée à la fin de notre pas, notre Robo déplacé,
        // l'adversaire encore à sa place, et écrite chez les deux (`S + 0` = `S₂ + 0`, le
        // plus petit `u16 [S + 0x1A]` calcule : le nôtre, 0 contre 1). L'adversaire, qui
        // passe après nous, la lit dans **ce** pas ; nous, au pas suivant `[CRA][CONFIRMÉ]`
        // (film `pickup_vue` : `S₂ + 0` bascule un pas avant `S + 0`, aux trois bascules).
        // Notre pistolet garde la valeur du début du pas (EXP-020, relevé 2).
        let sight = self.look();
        // Puis le pistolet (`UpdateGun` passe après `UpdateRobo`).
        let aim = self.aim.or(self.computed_aim).unwrap_or(fallback);
        // Fin de notre `UpdateRobo` : notre carnet d'effets vieillit, avec notre centre du pas
        // (`UpdateRoboEffects`, `0x020F9C7C`), juste avant le dessin.
        self.effects[0].step(aim.own_center, &self.effect_lengths);
        // Puis, après le dessin de nos effets, le halo du pod qui charge (`S + 0x3430` ≠ 0 :
        // `ChargeEffect(charge, fiche + 0xF6)`, `0x020F9C88`–`0x020F9CB0`).
        self.glows = ChargeGlows::default();
        if let Some(arm) = self.armament.as_ref().and_then(|a| a.pod.as_ref()) {
            let lengths = &self.effect_lengths.charge;
            if self
                .charge_glow
                .advance(arm.pod.charge, arm.params.charge_steps, lengths)
            {
                self.glows.pod = Some(self.charge_glow);
            }
        }
        if let Some(armament) = &mut self.armament {
            // On sépare les champs : le pistolet et la boîte aux lettres sont prêtés en même
            // temps, chacun à part.
            let Armament {
                gun,
                params,
                duel,
                foe,
                bomb,
                pod,
                ..
            } = armament;
            if let Some(order) = order {
                gun.obey(order, params);
            }
            let world = self.terrain.as_ref().map_or(&empty, |t| &t.world);
            // Un adversaire posé (film) reçoit toujours les coups ; un adversaire simulé ouvre
            // ou ferme sa boîte lui-même, à chaque pas.
            if self.foe.is_none() {
                foe.open = 1;
            }
            let mut strike = Strike {
                radius: duel.target_radius,
                in_sight: self.sees,
                attack: duel.attack,
                mailbox: foe,
                // Nous tirons les premiers.
                crate_hits: &[],
            };
            gun.step(params, &aim, world, &mut self.rand, Some(&mut strike));
            self.crate_hits.extend_from_slice(&gun.crate_hits);
            // Les effets nés dans notre pistolet attendent le tour suivant pour entrer dans
            // notre carnet (dessinés à partir de là).
            self.fresh_effects[0].extend_from_slice(&gun.effects);
            // Ses sons, à la suite de ceux du tour (le champ seul est emprunté : `self` entier
            // l'est déjà par le pistolet).
            request_gun_sounds(&mut self.sounds, 0, &gun.sounds);
            // Puis la bombe et le pod (après le pistolet, même Robo), les centres comme le
            // pistolet les a lus ; notre boîte : celle du Robo touchable, sinon une boîte jetée
            // (films).
            let mut spare = Mailbox::default();
            let own = if self.react.is_some() {
                &mut self.mailbox
            } else {
                &mut spare
            };
            let mut sounds = Vec::new();
            let glow = step_weapons(
                bomb.as_mut(),
                pod.as_mut(),
                self.bomb_start.or(computed_start).unwrap_or(aim.own_center),
                self.mover.walker.flag == 2,
                Pair {
                    own_center: aim.own_center,
                    foe_center: aim.target,
                    foe_position: self.target,
                    foe_radius: duel.target_radius,
                    world,
                },
                [own, foe],
                &mut sounds,
            );
            request_sounds(&mut self.sounds, 0, sounds);
            // Le halo de la bombe qui charge, dessiné pendant ce pas, à son point de départ.
            if let Some((charge, steps, start)) = glow {
                let lengths = &self.effect_lengths.charge;
                if self.charge_glow.advance(charge, steps, lengths) {
                    self.glows.bomb = Some((start, self.charge_glow));
                }
            }
        }
        // Puis l'adversaire (`UpdateRobo` passe après notre pistolet), et son pistolet.
        self.foe_turn(aim.own_center, sight);
        // La ligne de vue de ce pas, pour notre pas suivant.
        self.sees = sight;
        // Fin du pas : les deux Robos se repoussent s'ils se chevauchent (`PushRobos`,
        // EXP-021). Notre centre : celui que notre pistolet vient de lire ; celui de
        // l'adversaire : rafraîchi depuis (il a fait son pas après notre pistolet) ; dans son
        // dé, il ne fait pas de pas : son centre dans le dé, comme pour le pistolet (H-060 :
        // la pose simulée y est périmée, et l'attaque chargée visait un point lointain).
        let their_center = self
            .foe_center
            .or(self.deploying[1])
            .or_else(|| self.foe.as_ref().and_then(Foe::center))
            .unwrap_or(fallback.target);
        self.centers = Some((aim.own_center, their_center));
        self.push_robos();
        self.touch_arena();
        self.steps += 1;
    }

    /// Le pas de l'adversaire, après notre pistolet : simulé, son `UpdateRobo` (il ouvre sa
    /// boîte et réagit, EXP-022) puis son pistolet, qui vise `our_center` ; posé de
    /// l'extérieur (film), sa seule boîte aux lettres (PV retirés à chaque coup, sans
    /// réaction). Un adversaire qui se déploie (lancement) ne fait rien : sa boîte garde nos
    /// coups. `sight` : la ligne de vue de ce pas.
    fn foe_turn(&mut self, our_center: Vec3, sight: bool) {
        if self.deploying[1].is_some() {
            return;
        }
        let empty = CollisionWorld::default();
        let world = self.terrain.as_ref().map_or(&empty, |t| &t.world);
        let Some(armament) = &mut self.armament else {
            return;
        };
        let Armament {
            duel, foe, foe_hp, ..
        } = armament;
        match &mut self.foe {
            // Puis le pas de l'adversaire simulé (`UpdateRobo` passe après notre
            // pistolet) : il ouvre sa boîte et réagit (EXP-022).
            Some(simulated) => {
                // Les centres du pas précédent (le sien, puis le nôtre), comme pour nos ordres.
                let (_, his_before) = self
                    .centers
                    .unwrap_or((self.mover.walker.position, self.target));
                let FoeStepped {
                    quenched,
                    launch_sounds,
                    charge_hit,
                    charge_trail,
                    soul_off,
                } = simulated.step(
                    foe,
                    FoeTurn {
                        ours: self.mover.walker.position,
                        sees: sight,
                        rules: self.bout.rules(),
                        fighting: self.bout.phase == Phase::Fight,
                        camera: self.foe_camera.angle,
                        // Nous sommes passés : tels que notre pas de ce tour nous a laissés.
                        other_shooting: self.mover.shooting.is_some(),
                        // Notre centre de ce tour : notre `UpdateRobo` vient de le rafraîchir
                        // (`S + 0x308`), avant le sien (EXP-062).
                        centers: (his_before, our_center),
                        our_radius: simulated.params.duel.target_radius,
                        world,
                        our_mail: &mut self.mailbox,
                        our_guarded: self.health.guard != 0,
                        other_auto_fusing: auto_fusing(self.fusion.as_ref()),
                    },
                );
                *foe_hp = simulated.health.hp;
                self.target = simulated.mover.walker.position;
                request_sounds(
                    &mut self.sounds,
                    1,
                    robo_sounds(simulated.mover.sounds, simulated.animator.footstep),
                );
                request_sounds(&mut self.sounds, 1, launch_sounds);
                // Sa ruée, comme la nôtre : la touche dans **notre** carnet, à notre centre, et
                // son son sur notre pupitre ; la trace à ses pieds, dans le sien. Notre carnet a
                // déjà été dessiné (après notre `UpdateRobo`) : la touche n'y paraît qu'au tour
                // suivant, comme les effets des pistolets `[CRA][CONFIRMÉ EXP-068]` (démo 1,
                // tour 608 : le jeu ne la montre pas, puis à son image 1).
                if charge_hit && self.combat_mode != 0 {
                    self.fresh_effects[0].push(EffectBirth {
                        kind: EffectKind::Hit,
                        position: our_center,
                    });
                    request_sounds(&mut self.sounds, 0, [RoboSound::Body4]);
                }
                if let Some(feet) = charge_trail {
                    self.effects[1].spawn(EffectKind::GunWallHit, feet, 0x1000);
                }
                // Les effets nés pendant son `UpdateRobo` : ses balles éteintes, son choc contre
                // le contour (comme les nôtres).
                if !quenched.is_empty() {
                    request_sounds(&mut self.sounds, 1, [RoboSound::Overload]);
                }
                for place in quenched {
                    self.effects[1].spawn(EffectKind::Overload, place, 0x1000);
                }
                if let Some((place, direction)) = simulated.mover.surface.wall_hit {
                    self.effects[1].spawn_wall(place, direction);
                }
                // Sa fusion va finir, comme la nôtre ([`Training::fuse`]).
                if let Some(size) = soul_off {
                    self.effects[1].spawn(EffectKind::SoulOff, his_before, size);
                }
                // Fin de son `UpdateRobo` : son carnet d'effets vieillit, avec son centre.
                let center = simulated
                    .aim_points
                    .map_or(simulated.mover.walker.position, |(_, c)| c);
                self.effects[1].step(center, &self.effect_lengths);
                // Puis le halo de son pod qui charge, comme le nôtre.
                let lengths = &self.effect_lengths.charge;
                simulated.glows = ChargeGlows::default();
                if let Some(arm) = &simulated.pod
                    && simulated.charge_glow.advance(
                        arm.pod.charge,
                        arm.params.charge_steps,
                        lengths,
                    )
                {
                    simulated.glows.pod = Some(simulated.charge_glow);
                }
                // Son dessin : à moitié transparent ou non (EXP-048).
                self.translucent[1] = robo_translucent(
                    &simulated.mover,
                    simulated.params.mover.airdash.frozen_rush,
                    simulated.charge_frozen,
                    &simulated.health,
                );
                // Puis son pistolet, s'il se bat (ordre supposé symétrique du nôtre
                // `[CRA][vérifiée : juges de l'IA, EXP-062, où l'adversaire tire]` : l'adversaire du garage ne tire jamais) : son canon et
                // son centre viennent de sa pose, il vise notre centre de ce pas. Ses
                // balles ne touchent que si nous sommes touchables.
                let aim = match simulated.aim_points {
                    Some((muzzle, own_center)) => Aim {
                        muzzle,
                        target: our_center,
                        own_center,
                    },
                    None => {
                        approximate_aim(self.target, self.mover.walker.position, self.heights.0)
                    }
                };
                if let Some(gun) = &mut simulated.gun {
                    let mut strike = self.react.is_some().then_some(Strike {
                        radius: simulated.params.duel.target_radius,
                        in_sight: sight,
                        attack: simulated.params.duel.attack,
                        mailbox: &mut self.mailbox,
                        crate_hits: &self.crate_hits,
                    });
                    gun.step(
                        &simulated.params.gun,
                        &aim,
                        world,
                        &mut self.rand,
                        strike.as_mut(),
                    );
                    self.crate_hits.extend_from_slice(&gun.crate_hits);
                    self.fresh_effects[1].extend_from_slice(&gun.effects);
                    request_gun_sounds(&mut self.sounds, 1, &gun.sounds);
                }
                // Puis sa bombe et son pod (après son pistolet), comme les nôtres : leurs coups
                // vont dans notre boîte, celle du Robo touchable (sinon une boîte jetée) ; le
                // départ de sa bombe vient du dessin de son pas (sa copie figée s'il en a une).
                if simulated.pod.is_some() || simulated.bomb.is_some() {
                    let start = simulated
                        .params
                        .poser
                        .bomb_start(
                            &simulated.animator,
                            &simulated.mover,
                            simulated.drawn_frozen,
                        )
                        .unwrap_or(aim.own_center);
                    let mut spare = Mailbox::default();
                    let ours = if self.react.is_some() {
                        &mut self.mailbox
                    } else {
                        &mut spare
                    };
                    let mut sounds = Vec::new();
                    let glow = step_weapons(
                        simulated.bomb.as_mut(),
                        simulated.pod.as_mut(),
                        start,
                        simulated.mover.walker.flag == 2,
                        Pair {
                            own_center: aim.own_center,
                            foe_center: aim.target,
                            foe_position: self.mover.walker.position,
                            foe_radius: simulated.params.duel.target_radius,
                            world,
                        },
                        [&mut *foe, ours],
                        &mut sounds,
                    );
                    request_sounds(&mut self.sounds, 1, sounds);
                    // Le halo de sa bombe qui charge, à son point de départ, comme le nôtre.
                    if let Some((charge, steps, start)) = glow
                        && simulated.charge_glow.advance(charge, steps, lengths)
                    {
                        simulated.glows.bomb = Some((start, simulated.charge_glow));
                    }
                }
            }
            // Un adversaire posé : sa seule boîte aux lettres (PV retirés à chaque coup,
            // sans réaction).
            None => {
                if foe.kind != 0 {
                    *foe_hp -= damage(foe, duel.target_defense);
                }
                foe.clear();
            }
        }
        self.paint_foe();
    }

    /// La poussée entre Robos (`PushRobos`, EXP-021), à la fin de chaque tour, avec les
    /// centres du dernier pas.
    fn push_robos(&mut self) {
        // Un Robo dans son dé n'est pas repoussé `[CRA]` (vérifié : juge
        // `launch::the_charge_hits_a_deploying_robo`, deux tours aux cercles qui se chevauchent,
        // identiques au jeu ; sonde du 2026-12-10). Le code du jeu appelle pourtant `PushRobos`
        // à ces phases : un chevauchement sans attaque chargée n'a jamais été relevé.
        if self.deploying.iter().any(Option::is_some) {
            return;
        }
        let (Some(armament), Some((our_center, their_center))) = (&self.armament, self.centers)
        else {
            return;
        };
        let (our_radius, their_radius) = armament.duel.push_radii;
        let mut ours = Body {
            position: self.ours(),
            center: our_center,
            radius: our_radius,
            // Sous-état 8 (attaque chargée) : l'adversaire n'est pas poussé (EXP-021, EXP-031).
            holds_other: self.mover.charging.is_some(),
        };
        let mut theirs = Body {
            position: self.target,
            center: their_center,
            radius: their_radius,
            // De même pour l'adversaire dans son attaque chargée.
            holds_other: self
                .foe
                .as_ref()
                .is_some_and(|f| f.mover.charging.is_some()),
        };
        // Les places dessinées à ce tour, notées avant la poussée (voir `before_push`).
        self.before_push = Some([ours.position, theirs.position]);
        let touching = push_apart(&mut ours, &mut theirs);
        self.mover.walker.position = ours.position;
        self.target = theirs.position;
        if let Some(foe) = &mut self.foe {
            foe.mover.walker.position = theirs.position;
        }
        // Le contact (`PushRobos` : notre saleté active, `S + 0x32C` ; aucun des deux Robos
        // invulnérable, `S + 9` ; aucune Fusion pure en cours) : la saleté passe de l'un à
        // l'autre (`RoboContact`) `[CRA][code lu ; CONFIRMÉ EXP-073]`.
        if touching
            && self.health.guard == 0
            && let Some(foe) = &mut self.foe
            && foe.health.guard == 0
            && let (Some(ours), Some(theirs)) = (&mut self.fusion, &mut foe.fusion)
            && !ours.soul.is_boosted()
            && !theirs.soul.is_boosted()
            && let (Some(a), Some(b)) = (&mut ours.dirt, &mut theirs.dirt)
        {
            a.spread(b, &ours.rules);
        }
    }

    /// La lecture de la manette, en fin de tour (EXP-016) : `held` = les touches tenues à
    /// cet instant. Le pas suivant s'en servira.
    pub fn read_pad(&mut self, held: Buttons) {
        self.read_input(held, false);
    }

    /// Les réglages de *System* pour ce combat : la configuration des touches `keys`, et la
    /// caméra *REAR*, qui fait partir notre vue derrière notre Robo (`Match + 0x4C` ; jamais dans
    /// la rue) `[CRA][code lu, MatchStart ; CONFIRMÉ EXP-074]`. À poser avant le lancement.
    pub fn set_options(&mut self, keys: KeyConfig, rear: bool) {
        self.keys = keys;
        if rear && self.rear_view {
            self.camera.view = CameraView::Rear;
        }
    }

    /// Le cadre de viseur et « REAR » sont-ils à l'écran (`CameraModesPerPlayer`,
    /// `ToggleRearView`) : notre vue derrière notre Robo, une fois celui-ci en jeu ; jamais sur le
    /// théâtre de la Fusion pure (`FusionScene`).
    pub fn shows_rear_frame(&self) -> bool {
        self.camera.view == CameraView::Rear
            && self.deploying[0].is_none()
            && self
                .intro_camera
                .as_ref()
                .is_none_or(|(_, left)| *left == 0)
            && !self.on_theatre()
    }

    /// La manette en boutons, pour le lancement et le menu de pause (`PadToGameKeys`) : ils ne
    /// suivent pas la configuration des touches.
    fn raw_pad(&self) -> Pad {
        let raw = |b: Buttons| Buttons::from_bits(self.keys.pad_buttons(b.bits()));
        Pad {
            held: raw(self.pad.held),
            pressed: raw(self.pad.pressed),
            ..self.pad
        }
    }

    /// Le théâtre de la scène de la Fusion pure, s'il est à l'écran : pendant la scène, dès
    /// le premier tour de la chronologie (les tours de fondu montrent encore l'arène qui
    /// s'assombrit) (EXP-032).
    pub fn on_stage(&self) -> Option<Stage> {
        if !matches!(self.bout.phase, Phase::Scene { .. }) {
            return None;
        }
        self.fusion
            .and_then(|f| f.stage)
            .filter(|s| s.shown.is_some())
    }

    /// Le pas des pièces mobiles de l'arène, au début du tour (avant les Robos, relevé 10) :
    /// elles avancent si l'interrupteur est ouvert, et les mondes des deux Robos prennent leurs
    /// nouvelles matrices (copie à l'écriture : le monde est partagé par `Arc`).
    fn step_arena(&mut self) {
        if self.arena.is_still() {
            return;
        }
        self.take_crate_hits();
        let counting = self.arena_gate == ArenaGate::Open;
        if self.arena_gate == ArenaGate::OpensNextTurn {
            self.arena_gate = ArenaGate::Open;
        }
        // Les tapis poussent quand l'interrupteur du sol est ouvert (`[combat + 8]`), au même
        // tour que les pièces se mettent à compter `[CRA][CONFIRMÉ EXP-062]` (`stage015` après le
        // lancement : poussée posée au tour de l'image 4160, un tour après l'ouverture).
        let belts = if counting {
            self.arena.belt_speed
        } else {
            Fx32::ZERO
        };
        self.params.belt_speed = belts;
        if let Some(foe) = &mut self.foe {
            foe.params.mover.belt_speed = belts;
        }
        self.arena.advance(counting);
        // Les sons de l'arène passent en tête du tour, avant ceux des Robos (EXP-057).
        self.sounds.extend_from_slice(&self.arena.sounds);
        self.apply_arena();
    }

    /// Les coups aux caisses du tour d'avant, dans les deux mondes (`0x0202EE80`) : leurs PV,
    /// et leur bousculade, pour ce passage du décor seulement (EXP-046).
    fn take_crate_hits(&mut self) {
        self.arena.kicks.clear();
        for hit in std::mem::take(&mut self.crate_hits) {
            self.arena.kick(hit.object, hit.kick);
            if let Some(terrain) = &mut self.terrain {
                let world = &mut Arc::make_mut(terrain).world;
                world.objects[hit.object].hp -= hit.damage;
                // Laissée à 0 PV ou moins (`DamageCrate` répond 4) : les débris (re)partent, à
                // la place de la caisse avant sa bousculade (EXP-047, palier 4).
                if world.objects[hit.object].hp <= 0 {
                    self.arena.break_crate(world, hit.object);
                }
            }
            if let Some(foe) = &mut self.foe {
                Arc::make_mut(&mut foe.params.terrain).world.objects[hit.object].hp -= hit.damage;
            }
        }
    }

    /// Les matrices des objets des deux mondes, d'après le décor ([`ArenaMotion::apply`]).
    fn apply_arena(&mut self) {
        self.arena.posed = true;
        if let Some(terrain) = &mut self.terrain {
            self.arena.apply(&mut Arc::make_mut(terrain).world);
        }
        if let Some(foe) = &mut self.foe {
            self.arena
                .apply(&mut Arc::make_mut(&mut foe.params.terrain).world);
        }
    }

    /// Le dessin de l'arène à la fin d'un tour du lancement : il pose les objets portés par le
    /// décor s'ils ne le sont pas encore (le décor ne bouge pas avant le combat) `[CRA][hypothèse
    /// vérifiée, EXP-062]`.
    pub fn pose_decor(&mut self) {
        if !self.arena.posed && !self.arena.is_still() {
            self.apply_arena();
        }
    }

    /// Les blocs touchés pendant ce pas, par notre Robo puis l'adversaire, se mettent en
    /// route (`0x02025D2C` → `0x0202EE00`).
    fn touch_arena(&mut self) {
        let foe = self.foe.as_ref().and_then(|f| f.mover.surface.lift);
        for object in [self.mover.surface.lift, foe].into_iter().flatten() {
            self.arena.touch(object);
        }
    }

    /// Le pas des deux caméras : elles cadrent les positions de la fin du pas précédent.
    fn camera_step(&mut self) {
        if self.hold_camera {
            return;
        }
        // L'ouverture d'un combat sans lancement : des pas de l'intro.
        if let Some((path, left)) = &mut self.intro_camera
            && *left > 0
        {
            *left -= 1;
            self.camera.intro(&self.camera_params, path);
            self.foe_camera.intro(&self.camera_params, path);
            self.lamp_two = Some(self.ours() - self.camera.eye);
            return;
        }
        let ours = subject(self.ours(), self.heights.0);
        let theirs = subject(self.target, self.heights.1);
        self.camera.step(&self.camera_params, ours, theirs);
        self.foe_camera.step(&self.camera_params, theirs, ours);
        // Juste après la caméra, la lampe 2 : de l'œil vers notre Robo (EXP-038, H-053) ;
        // seulement en phase 5 (le seul appel de `SetLightToward`, `CombatMain`) : pendant le
        // départ et le KO, elle garde sa direction `[CRA][code lu ; CONFIRMÉ EXP-068]` (démo 1,
        // notre Robo doré pendant le fondu de fin).
        if self.bout.phase == Phase::Fight {
            self.lamp_two = Some(self.ours() - self.camera.eye);
        }
    }

    /// Comme [`Training::read_pad`], avec le stylet : `touching` = posé sur l'écran tactile
    /// (le client : T, ou Y de la manette).
    pub fn read_input(&mut self, held: Buttons, touching: bool) {
        let held = Buttons::from_bits(self.keys.game_keys(held.bits()));
        self.pad = self.pad.read_with(held, touching);
    }

    /// Le fondu que ce tour pose dans les deux luminosités maîtres (fx32 : 0 normal, −16,0
    /// noir, +16,0 blanc ; `hud2d::master_brightness`) : celui de l'arbitre, sauf sur le
    /// théâtre de la Fusion pure, où `FusionScene` les remet à 0 à chaque tour
    /// (`SetBrightnessA(0)`, `SetBrightnessB(0)`) ; à son dernier tour, le fondu de retour
    /// (`FadeStart`) les repose aussitôt au noir (−16,0) : la dernière écriture gagne
    /// `[CRA][code lu ; CONFIRMÉ EXP-051]`.
    ///
    /// Le jeu range la luminosité (comme les calques visibles) dans une copie recopiée au
    /// VBlank (`Flush2dShadows`) : elle arrive à l'écran une image après la 3D du même tour ; un
    /// tour durant deux images, la première montre encore celle du tour d'avant
    /// `[CRA][code lu ; CONFIRMÉ EXP-051, relevé 2]`.
    pub fn shown_fade(&self) -> i32 {
        self.shown_fade_on(1)
    }

    /// Comme [`Training::shown_fade`], pour l'écran du bas : un fondu qui ne le règle pas
    /// (masque d'écrans, `Fade::screens`) le laisse à 0 (le fondu de la scène de la Fusion
    /// pure, EXP-051).
    pub fn shown_fade_bottom(&self) -> i32 {
        self.shown_fade_on(2)
    }

    /// Le fondu posé à ce tour sur les écrans du masque `screen` (1 : haut, 2 : bas).
    fn shown_fade_on(&self, screen: u8) -> i32 {
        if self.on_theatre() || self.bout.fade.screens & screen == 0 {
            return 0;
        }
        self.bout.fade.value.raw()
    }

    /// Le tour joué était un tour du théâtre, hors le dernier (qui rend la main au combat :
    /// l'arbitre est déjà revenu au combat) : luminosités à 0 et calque BG1 caché.
    pub fn on_theatre(&self) -> bool {
        self.theatre.is_some() && matches!(self.bout.phase, Phase::Scene { .. })
    }

    /// Le HUD de la scène de la Fusion pure : pendant le fondu d'entrée et sur le théâtre, le
    /// jeu pose les deux étiquettes en (0 ; 190), hors de l'écran (`FusionScene`,
    /// `0x020E551C`), et cache le calque BG1 (le fond de l'arène) sur le théâtre
    /// (`SetViewFlagBit4`, bits 8 à 12 de `DISPCNT`) `[CRA][code lu ; CONFIRMÉ EXP-051,
    /// relevé 2]`.
    pub fn in_fusion_scene(&self) -> bool {
        self.scene_fading || self.theatre.is_some()
    }

    /// Les couleurs de nos cinq modèles telles que le dernier pas les a laissées après son
    /// dessin (`ResetRoboColors`, `ApplyPartTint`) : celles du Robo au début de la scène de la
    /// Fusion pure (EXP-051).
    pub fn colors_after_draw(&self) -> [Colors; 5] {
        self.after_draw
    }

    /// La peinture de notre Robo pour le dessin de ce tour, puis ses couleurs pour le dessin
    /// suivant (EXP-051 ; `UpdateRobo`, `0x020F9974..0x020F9AE0`, puis `0x020F9C24..0x020F9C70`)
    /// `[CRA][code lu]` :
    /// - la jauge a rendu 4 (fusion en cours) : la dorure, la lampe 2 seule, les textures
    ///   détachées (depuis le tour 31 de la scène) ;
    /// - elle a rendu 5 (fusion finie) : textures rattachées, couleurs remises puis teintées par
    ///   la saleté du moment (après la salissure de [`Training::fuse`] `[CRA][code lu]` :
    ///   `SoulUpdate` appelle `SoilRobo` en mode 1 avant de rendre 5, puis `UpdateRobo` fait
    ///   `ResetRoboColors` et `ApplyPartTint`), lampes 0 et 1 ;
    /// - sinon : les couleurs recalculées après le dessin d'avant, lampes et textures comme
    ///   elles étaient.
    ///
    /// Après le dessin, le jeu remet les couleurs (`ResetRoboColors`) et les teinte
    /// (`ApplyPartTint`) : ce sont celles du dessin suivant. Les lampes et les textures, elles,
    /// restent. La lueur de l'attaque chargée (`ChargeGlow`) s'ajoute par-dessus, au dessin.
    fn paint_ours(&mut self) {
        let tint = match &self.fusion {
            Some(f) => {
                let dirt = f.dirt.unwrap_or_else(|| Dirt::clean(&f.rules));
                crate::paint::tint(&dirt, &self.dirt_colors)
            }
            None => [Colors::START; 5],
        };
        let before = self.paint[0];
        self.paint[0] = match self.soul_update.take() {
            Some(SoulUpdate::Boosted) => Paint::GOLD,
            Some(SoulUpdate::Ended) => Paint {
                colors: tint,
                ..Paint::START
            },
            _ => Paint {
                colors: self.after_draw,
                ..before
            },
        };
        self.after_draw = tint;
    }

    /// La peinture de l'adversaire pour son prochain dessin, comme la nôtre
    /// ([`Training::paint_ours`]) : doré au pas où sa fusion part, teint de sa saleté au pas où
    /// elle finit, sinon ses couleurs d'après le dessin d'avant `[CRA][code lu : les deux Robos
    /// passent par le même `UpdateRobo` ; CONFIRMÉ EXP-074 : hadron18, Hadron doré]`.
    fn paint_foe(&mut self) {
        let dirt_colors = self.dirt_colors;
        let Some(foe) = self.foe.as_mut() else {
            return;
        };
        let tint = match &foe.fusion {
            Some(f) => match f.dirt {
                Some(dirt) => crate::paint::tint(&dirt, &dirt_colors),
                None => [Colors::START; 5],
            },
            None => [Colors::START; 5],
        };
        let before = self.paint[1];
        self.paint[1] = match foe.soul_update.take() {
            Some(SoulUpdate::Boosted) => Paint::GOLD,
            Some(SoulUpdate::Ended) => Paint {
                colors: tint,
                ..Paint::START
            },
            _ => Paint {
                colors: foe.after_draw,
                ..before
            },
        };
        foe.after_draw = tint;
    }

    /// La Fusion pure du Robo `robo` (0 : le nôtre, 1 : l'adversaire simulé).
    fn fusion_of(&mut self, robo: usize) -> Option<&mut Fusion> {
        match robo {
            0 => self.fusion.as_mut(),
            _ => self.foe.as_mut()?.fusion.as_mut(),
        }
    }

    /// La jauge de la Fusion pure, à la fin du pas de notre Robo (EXP-032) : l'activation si le
    /// Robo a touché l'écran au bout du tronc commun (`touched`), la mise à jour (le rinçage de
    /// la saleté), la photo et la salissure à la fin de la fusion, puis les multiplicateurs et
    /// les réglages des jambes. Rend `true` au pas où la fusion finit.
    fn fuse(&mut self, touched: bool) -> bool {
        let Some(fusion) = &mut self.fusion else {
            return false;
        };
        let update = fusion.step(touched, self.mover.soiling);
        self.soul_update = Some(update);
        // La jauge retombe à 10 : l'effet `SB_OFF` (appel 17, `0x02101A1C`) naît au centre de
        // notre Robo (celui du pas d'avant ; la mise à jour du carnet le recolle au centre de ce
        // pas), échelle = taille du corps / 10 `[CRA][code lu ; CONFIRMÉ EXP-046]` (scène
        // `fusion`).
        if fusion.soul.warns() {
            let center = self.centers.map_or(self.mover.walker.position, |c| c.0);
            self.effects[0].spawn(EffectKind::SoulOff, center, fusion.size);
        }
        let ended = update == SoulUpdate::Ended;
        let (multipliers, legs) = fusion.effects(update);
        self.params.walk.max_speed = scaled(fusion.base[0], legs[0]);
        self.params.airdash.double_jump_height = scaled(fusion.base[1], legs[1]);
        self.params.airdash.dash_speed = scaled(fusion.base[2], legs[2]);
        let Some(m) = multipliers else {
            return ended;
        };
        // Rangés sur 16 bits par le jeu, lus signés (`ldrsh`) sauf la défense.
        if let Some(armament) = &mut self.armament {
            armament.duel.attack = i32::from(m.gun as i16);
            if let Some(arm) = &mut armament.bomb {
                arm.attack = i32::from(m.bomb as i16);
            }
            if let Some(arm) = &mut armament.pod {
                arm.attack = i32::from(m.pod as i16);
            }
            if let Some(charge) = &mut armament.charge {
                charge.damage = m.charge as i16;
            }
            // L'attaque en l'air prend les mêmes dégâts (`objet + 0x7A2`, EXP-037).
            if let Some(charge) = &mut armament.air_charge {
                charge.damage = m.charge as i16;
            }
        }
        if let Some(react) = &mut self.react {
            react.defense = m.defense;
        }
        ended
    }
}
