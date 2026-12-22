//! La marche et le saut, de la croix à la position : les morceaux d'EXP-017 assemblés dans
//! l'ordre d'`UpdateRobo` (relevés 15 et 16). Référence : docs/re/systems/movement.md.
//!
//! Image : une chaîne de montage. La croix et la caméra donnent la direction voulue. Au sol,
//! le Robo tourne vers elle, la pédale règle la vitesse, direction × vitesse donne l'envie et
//! `IntegrateMotion` le fait avancer. En l'air, il garde son élan et la croix le pousse un
//! peu (contrôle en l'air), pendant que le ressort et la gravité s'occupent de la hauteur.
//!
//! L'airdash (relevé 17) : préparation, élan en ligne droite, fin ; puis l'air normal.
//!
//! Ce qui n'est **pas** ici : les variantes 5 et 7 de l'airdash, les pentes, les murs, les
//! coups reçus.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::bomb::{Bomb, BombCall, BombParams, ShellState};
use crate::charge::{Charge, ChargeInput, ChargeView};
use crate::collision::CollisionWorld;
use crate::direction::{TurnParams, ground_speed, turn, wish_direction};
use crate::dirt::Soiling;
use crate::ground::{Footing, GroundParams, Outcome, follow_ground};
use crate::gun::{Gun, GunOrder, GunParams, ShotKind};
use crate::hit::Mailbox;
use crate::motion::{MotionFlag, MotionParams, integrate};
use crate::pod::{Pod, PodParams};
use crate::react::{
    self, Down, GET_UP_STEPS, Health, Outcome as ReactOutcome, ReactParams, Reaction, Timer,
};
use crate::slide::{Bubble, slide};
use crate::sound::{RoboSound, StepSounds};
use crate::tuning::BodyType;
use crate::vertical::{JumpParams, Vertical};
use crate::{Buttons, Pad};

/// L'arène vue par un Robo qui s'y déplace : le monde des collisions, et sa bulle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terrain {
    pub world: CollisionWorld,
    pub bubble: Bubble,
}

/// Les réglages de la marche, lus dans la structure du Robo. `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WalkParams {
    pub turn: TurnParams,
    /// Vitesse maximale au sol (`S + 0x39F8`).
    pub max_speed: Fx32,
    /// Accélération au sol (`S + 0x3A00`).
    pub accel: Fx32,
    /// Coefficient de l'envie (`S + 0x44` ; relevé : 1,0).
    pub coefficient: Fx32,
    pub motion: MotionParams,
}

/// Le contrôle en l'air (`0x020F5EC4`–`0x020F5F34`). `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AirParams {
    /// Poussée de la croix par pas (`S + 0x3A10` ; relevé : 836).
    pub accel: Fx32,
    /// Vitesse horizontale maximale en l'air (`u16 S + 0x3A0E` ; relevé : 11 316).
    pub max_speed: Fx32,
}

/// Ce qui change d'un pas à l'autre pendant la marche.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Walker {
    /// Position (`S + 0x70`) et élan (`S + 0x7C`).
    pub position: Vec3,
    pub velocity: Vec3,
    /// Direction de marche (`S + 0x94`) et vitesse au sol (`S + 0x68`).
    pub direction: Vec3,
    pub speed: Fx32,
    /// Drapeau d'`IntegrateMotion` (`S + 1`) : 2 = en l'air (avancer seulement).
    pub flag: MotionFlag,
    /// Le « haut » du sol sous le Robo (`S + 0xB8`).
    pub ground: Vec3,
}

impl Walker {
    /// Un pas de marche au sol, sans saut. `camera_angle` = l'angle de la caméra **déjà mise
    /// à jour** pour ce pas (la caméra passe avant le Robo, relevé 15).
    pub fn step(&mut self, held: crate::Buttons, camera_angle: Angle, params: &WalkParams) {
        let wish = wish_direction(held, camera_angle).unwrap_or(Vec3::ZERO);
        self.ground_step(wish, false, params);
    }

    /// Le pas au sol : virage et vitesse (sautés pendant la reprise à l'atterrissage), envie,
    /// `IntegrateMotion`. La gravité, ajoutée puis retirée par `IntegrateMotion` sur un sol
    /// plat, ne change rien ici, au bit près.
    fn ground_step(&mut self, wish: Vec3, recovering: bool, params: &WalkParams) {
        self.ground_step_halting(wish, recovering, params, Halt::No);
    }

    /// Comme [`Walker::ground_step`] ; `halt` : ce qui change entre le virage et
    /// `IntegrateMotion` quand une commande part à ce pas. Rend la vitesse au sol d'avant
    /// l'arrêt.
    fn ground_step_halting(
        &mut self,
        wish: Vec3,
        recovering: bool,
        params: &WalkParams,
        halt: Halt,
    ) -> Fx32 {
        if !recovering && turn(&mut self.direction, &mut self.speed, wish, &params.turn) {
            self.speed = ground_speed(self.speed, wish, params.max_speed, params.accel);
        }
        let speed = self.speed;
        match halt {
            Halt::No => {}
            // Visée de la bombe : vitesse et élan à 0 (`0x020F6280`–`0x020F6290`).
            Halt::Bomb => {
                self.speed = Fx32::ZERO;
                self.velocity = Vec3::ZERO;
            }
            // Attaque chargée : vitesse au sol à 0 et drapeau 2 (`0x020F6478`–`0x020F6484`) ;
            // l'élan est gardé, et `IntegrateMotion` (drapeau 2) en avance seulement.
            Halt::Charge => {
                self.speed = Fx32::ZERO;
                self.flag = 2;
            }
        }
        // L'envie = direction × arrondi(vitesse × coefficient) (`0x020F8B40`–`0x020F8B84`).
        let envie = self
            .direction
            .scale(self.speed.mul_round(params.coefficient));
        integrate(
            &mut self.position,
            &mut self.velocity,
            &mut self.flag,
            envie,
            self.ground,
            params.motion,
        );
        speed
    }
}

/// Durée du relevé après un DOWN de lave (`0x020F814C` : `0x1E`) `[CRA][CONFIRMÉ EXP-036]`.
const LAVA_GET_UP_STEPS: i16 = 30;

/// Ce qui arrête le pas au sol quand une commande part (entre le virage et
/// `IntegrateMotion`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Halt {
    No,
    Bomb,
    Charge,
}

/// Le contrôle en l'air : élan horizontal + `accel × voulue` (produits tronqués), ramené à
/// `max_speed` s'il la dépasse ; la hauteur de l'élan n'est pas touchée.
pub fn air_control(velocity: &mut Vec3, wish: Vec3, air: &AirParams) {
    let mut pushed = Vec3::mul_add(air.accel, wish, *velocity);
    pushed.y = Fx32::ZERO;
    if pushed.length() > air.max_speed {
        pushed = pushed.normalize().scale(air.max_speed);
    }
    velocity.x = pushed.x;
    velocity.z = pushed.z;
}

/// L'airdash, variante « `S + 4` = 6 » (la seule relevée ; les variantes 5 et 7, choisies par
/// un réglage `[r10 + 0x1AC]`, sont inconnues). `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AirdashParams {
    /// Pas de préparation (`S + 0x3A18` ; relevé : 2).
    pub prep_steps: i16,
    /// Pas d'élan (`u16 S + 0x3A20` ; relevé : 5).
    pub dash_steps: u16,
    /// Vitesse de l'élan, par pas (`S + 0x3A24` ; relevé : 6,0).
    pub dash_speed: Fx32,
    /// Supplément de reprise posé à la fin de l'élan (`S + 0x3A1A` ; relevé : 8).
    pub lag_bonus: i16,
    /// Airdashes par saut, rendus à l'atterrissage (`S + 0x3A28`, ou `S + 0x3A2A` pour un
    /// corps de type 1 : [`BodyType::airdash_count`] ; relevé : 2).
    pub count: i8,
    /// Le type du corps : il choisit la variante de l'airdash ([`AirdashKind::of`]).
    pub body_type: BodyType,
    /// Hauteur du double saut d'un corps de type 1 (`S + 0x3A1C`, le trio `body + 0x1B0` ;
    /// 16,0 en « normal ») `[CRA]` (code lu, `0x020F6CA0`–`0x020F6D00`, EXP-025).
    pub double_jump_height: Fx32,
    /// Rotation de l'élan autour de l'axe horizontal perpendiculaire (`−[body + 0x1C0]`).
    pub tilt: Angle,
    /// Virage maximal par pas de l'élan dirigeable d'une transformation, en crans d'angle
    /// (`s16 S + 0x3A06`, recopié de `body + 0x1F2` ; 910 ≈ 5° pour `SP_07`) `[CRA]` (code lu,
    /// `0x020F7650`–`0x020F766C`, EXP-025).
    pub transform_turn: i16,
    /// Le Robo est dessiné figé pendant l'élan (`[body + 0x1BE]` ≠ 0, `BB_*`, `SV_*`, `UG_03`) :
    /// sans effet sur le mouvement, seulement sur le dessin et les points de visée
    /// ([`crate::training::FrozenDraw`], EXP-025).
    pub frozen_rush: bool,
}

/// La variante d'un airdash, choisie au départ par le type du corps (`0x020F5DE0`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AirdashKind {
    /// `S + 4` = 6 (`0x020F6D3C`) : préparation, puis élan en ligne droite (type 0, `SP_07`).
    Dash,
    /// `S + 4` = 5 (`0x020F6C28`) : préparation, puis un **double saut** vers le haut
    /// (type 1 : `LS_*`, `AB_*`, `FV_*`…) `[CRA]` (code lu, EXP-025).
    DoubleJump,
    /// `S + 4` = 7 (`0x020F6EC4`) : la **transformation** des types 2 et 3 (`LT_*`, `SP_03`,
    /// `UG_05`…) : le Robo avance dès la préparation (état 35), puis un élan dirigeable à la
    /// croix (état 26), puis un retour qui avance encore (état 36) `[CRA]` (code lu, EXP-025).
    /// Seul le déplacement est reproduit : les armes utilisables pendant l'élan (pistolet,
    /// bombe, pod, `0x020F70C0`–`0x020F75C0`) attendent la sous-étape 8.2 `[INCONNU]`.
    Transform,
}

impl AirdashKind {
    /// La variante d'un corps (`0x020F5DE0`).
    pub fn of(body_type: BodyType) -> Self {
        match body_type.airdash_substate() {
            5 => AirdashKind::DoubleJump,
            7 => AirdashKind::Transform,
            _ => AirdashKind::Dash,
        }
    }
}

/// Tous les réglages d'un Robo qui marche, saute et fait des airdashes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoverParams {
    pub walk: WalkParams,
    pub air: AirParams,
    pub jump: JumpParams,
    pub airdash: AirdashParams,
    /// Vitesse de descente d'un tir en l'air, une fois le pistolet parti (fiche commune
    /// `+0x48`, 0,75 par pas ; EXP-019, relevé 6).
    pub shot_descent: Fx32,
    /// Durée du geste du pod (`cmn001 + 0x04`, 3 pas ; EXP-030).
    pub pod_gesture: i16,
    /// Durée du geste d'un pod de type 2 (`cmn001 + 0x34`, 15 pas ; EXP-037).
    pub hadron_pod_gesture: i16,
    /// Durée de la pause après la salve d'une bombe de type 2 (`cmn001 + 0x32`, 38 pas ;
    /// EXP-037).
    pub hadron_bomb_pause: i16,
    /// Rayon de la bulle de collision (`fx32 body + 0x234`) : en l'air pendant une reprise,
    /// la vitesse verticale est bornée à ± 2 fois lui (`0x020F5F58`–`0x020F5F7C`, EXP-025).
    pub bubble_radius: Fx32,
    /// Les réglages d'`IntegrateMotion` sur la glace de l'arène ([`ice_motion`]) ; ceux du
    /// sol ordinaire sont [`WalkParams::motion`].
    pub ice: MotionParams,
    /// La vitesse des tapis de l'arène (fiche + 0x164 : 0,5 dans `stage015`), 0 tant que
    /// l'interrupteur du sol (`[combat + 8]`) est fermé.
    pub belt_speed: Fx32,
    /// Les saletés que le pas du Robo ajoute lui-même ([`SoilAmounts`]) ; 0 hors du vrai combat.
    pub soil: SoilAmounts,
}

/// Les saletés que le pas d'un Robo ajoute lui-même (`SoilRobo` dans `UpdateRobo`)
/// `[CRA][code lu ; CONFIRMÉ EXP-062]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SoilAmounts {
    /// Un airdash qui part : les jambes (fiche des jambes `+0xA0`, genre 5, `0x020F5EC0`).
    pub airdash: u16,
    /// L'attaque chargée en l'air qui part : le corps (fiche du corps `+0x42`, genre 1,
    /// `0x020F64C8`).
    pub air_charge: u16,
}

/// La saleté du départ d'un DOWN de lave (genre 6 du coup) : 3 600 à toutes les pièces, hors
/// du KO (`0x020F86A0`, `0x020F8968`) `[CRA][code lu ; CONFIRMÉ EXP-062]`.
const LAVA_SOIL: i32 = 0xE10;

/// Les réglages d'`IntegrateMotion` sur la glace (`UpdateRobo`, `0x020F95E4`–`0x020F9624`)
/// `[CRA][CONFIRMÉ EXP-036]` (code lu, relevé 6) : `S + 0x3C` ← 0 (jamais de saut direct à
/// l'envie), `S + 0x40` ← `blend` (fiche de l'arène + 0x170), `S + 0x64` ← `slope_gravity`
/// (fiche + 0x174) ; le coefficient de l'envie `S + 0x44` reste 1,0. Hors de la glace : 1,0,
/// 1,0, 0 ([`crate::tuning::FLAT_GROUND_MOTION`]).
pub const fn ice_motion(blend: Fx32, slope_gravity: Fx32) -> MotionParams {
    MotionParams {
        limit: Fx32::ZERO,
        blend,
        slope_gravity,
        push: Vec3::ZERO,
    }
}

impl MoverParams {
    /// Les réglages d'un pas sur ce sol : ceux de [`MoverParams::ice`] sur la glace, et la
    /// poussée du sol (`S + 0xA0`) pour `IntegrateMotion`.
    pub fn on_surface(&self, surface: &Surface) -> MoverParams {
        let motion = if surface.ice {
            self.ice
        } else {
            self.walk.motion
        };
        MoverParams {
            walk: WalkParams {
                motion: MotionParams {
                    push: surface.push,
                    ..motion
                },
                ..self.walk
            },
            ..*self
        }
    }
}

/// Où en est un airdash : pas de préparation restants (`S + 0x24`), puis pas d'élan restants
/// (`u16 S + 0x18`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Airdash {
    pub prep_left: i16,
    pub dash_left: u16,
    pub kind: AirdashKind,
}

/// Un Robo qui marche, saute et fait des airdashes : la marche (horizontal, `Walker`) et le
/// ressort (vertical, `Vertical`), synchronisés à chaque pas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mover {
    pub walker: Walker,
    pub vertical: Vertical,
    /// Airdashes restants pour ce saut (`s8 S + 3`).
    pub airdashes: i8,
    /// L'airdash en cours (`S + 4` = 6), s'il y en a un.
    pub airdash: Option<Airdash>,
    /// L'orientation de l'élan (`S + 0xC4`), fixée au départ de l'airdash.
    pub orientation: Vec3,
    /// Le tir en cours, côté Robo (`S + 4` = 1), s'il y en a un.
    pub shooting: Option<Shooting>,
    /// La visée de la bombe en cours, côté Robo (`S + 4` = 2), s'il y en a une (EXP-028).
    pub bombing: Option<Bombing>,
    /// Le geste du pod en cours, côté Robo (`S + 4` = 4), s'il y en a un (EXP-030).
    pub podding: Option<Podding>,
    /// L'attaque chargée en cours (`S + 4` = 8), s'il y en a une (EXP-031).
    pub charging: Option<Charge>,
    /// La pause après la salve d'une bombe de type 2 (`S + 4` = 3), s'il y en a une (EXP-037).
    pub pausing: Option<Pausing>,
    /// Pas un champ du jeu : au pas où la visée (ou l'attaque chargée) commence, ou au pas du
    /// saut (EXP-037), la vitesse au sol d'avant l'arrêt
    /// (`S + 0x68` est remis à 0 **après** l'animation du sol, qui l'a lue) ; `None` sinon.
    pub halted_speed: Option<Fx32>,
    /// Pas un champ du jeu : au pas où un coup coupe la reprise d'un atterrissage, la reprise
    /// telle que la machine à états l'a laissée, juste avant que le sursaut ne l'efface (le
    /// jeu anime encore la reprise à ce pas-là, puis la boîte aux lettres la coupe
    /// `[CRA][CONFIRMÉ EXP-037]` : `bomb007`, `bomb025`, `bomb036`, auto-touche pendant une
    /// reprise ; état 17, horloge avancée) ; `None` sinon.
    pub cut_recovery: Option<Vertical>,
    /// Pas un champ du jeu : ce qu'un coup accepté à ce pas a coupé ([`Cut`]) ; vide sinon.
    pub cut: Cut,
    /// Pas un champ du jeu : la saleté que ce pas ajoute aux pièces (`SoilRobo`) ; remise à
    /// zéro au début de chaque pas, versée dans la saleté par l'appelant (`Fusion::step`).
    pub soiling: Soiling,
    /// Le bit `0x100` des drapeaux du dessin (`S + 0x2A`) : ce pas a joué la branche du DOWN
    /// (`S + 4` = 10, `0x020F7D58`) et le DOWN continue (posé à la fin de la branche ; un DOWN
    /// qui finit, ou qui commence par la boîte aux lettres, ne le pose pas). Les drapeaux sont
    /// remis à zéro au début de chaque pas `[CRA][code lu ; CONFIRMÉ EXP-062]` (films du
    /// combat : posé exactement aux pas de DOWN, sauf le premier). L'IA le lit (classe 4).
    pub down_flag: bool,
    /// Le bit `0x400` des drapeaux du dessin : le Robo n'a pas pris les coups à ce pas (boîte
    /// fermée), ou il est dans un airdash à dessin figé (`body + 0x1BE` ≠ 0)
    /// (`0x020F97E0`–`0x020F9824`) `[CRA][code lu]`. L'IA le lit (la fuite en mode 1).
    pub closed_flag: bool,
    /// Le bit `0x20` des drapeaux du dessin : ce pas a joué l'attaque chargée (son entrée et
    /// chacun de ses pas, `0x020F5050`) `[CRA][code lu]`. L'IA le lit (la fuite en mode 1).
    pub charge_flag: bool,
    /// Le bit `2` des drapeaux du dessin : ce pas a joué l'airdash classique (sous-état 6,
    /// `0x020F6EB4`), sa préparation, son élan **et** son pas de fin (`0x020F6E80`, le sous-état
    /// déjà quitté) `[CRA][code lu]`. `UpdateRobo` le lit pour le dessin à moitié transparent
    /// d'un élan figé (EXP-048) : la console le montre encore au pas de fin.
    pub rush_flag: bool,
    /// `S + 0x2C` : les actions encore possibles au bout de ce pas, que l'IA relit au tour
    /// suivant ([`SHOW_READY`] pour sauter ou tirer, [`SHOW_IDLE`] et ses armes libres). Vidées
    /// au début du pas ; `| 3` dans le sous-état 0, en l'air ou hors reprise au sol ; revidées
    /// par une action qui part dans le tronc des commandes, complétées s'il n'en part aucune
    /// (`UpdateRobo`, `0x020F5050`) `[CRA][code lu]`.
    pub show_flags: u16,
    /// Pas un champ du jeu : les sons que la machine à états a demandés pendant ce pas, sur le
    /// pupitre de ce Robo (EXP-057) ; vidé au début de chaque pas.
    pub sounds: StepSounds,
    /// La réaction à un coup reçu (`S + 4` = 9 à 12), s'il y en a une (EXP-022).
    pub reaction: Option<Reaction>,
    /// La normale du mur touché par le dernier glissement, nulle sans contact (`S + 0xAC`) :
    /// le DOWN s'y arrête net (EXP-022).
    pub wall: Vec3,
    /// À remplir par l'appelant avant le pas : le regard actuel (`S + 0xF4`) si l'adversaire
    /// **n'est pas en vue** (`S + 0` = 0), `None` s'il l'est. Un airdash lancé sans croix
    /// s'oriente alors sur ce regard, et non vers l'adversaire : la branche « en l'air »
    /// (`0x020F5C40`–`0x020F5C90`) range dans `sp + 0x148` la direction de l'adversaire s'il
    /// est en vue, sinon le regard, et le départ de l'airdash la reprend (`0x020F5E84`)
    /// `[CRA][CONFIRMÉ EXP-025]` (relevé 3 : `SP_12`, adversaire caché, regard (0, 0, 1)).
    pub blind_look: Option<Vec3>,
    /// Ce que le Robo sait du sol qu'il touche, lu à la fin de chaque pas (EXP-036).
    pub surface: Surface,
}

/// Ce qu'`UpdateRobo` tire, à la fin du pas, du bloc résultat des collisions (`monde +
/// 0x8800…`, les drapeaux et matrices du dernier objet touché, gardés tant que rien n'est
/// touché) `[CRA][CONFIRMÉ EXP-036]` (code lu `0x020F94C8`–`0x020F968C` ; relevés 6 à 10).
/// Ces lectures n'ont lieu que dans la branche « posé » du suivi du sol, juste après que le
/// fil à plomb a écrit le bloc : elles portent donc sur l'objet sous les pieds du Robo
/// `[CRA][CONFIRMÉ EXP-038]` (code lu ; film `leg_leg001_stage015`). En l'air, rien n'est relu
/// (sol trop bas : poussée remise à zéro, `0x020F96AC`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    /// Le dernier objet sur lequel le Robo s'est posé ; `None` : jamais posé.
    pub object: Option<usize>,
    /// Sur la glace (`monde + 0x880C`) : les réglages d'`IntegrateMotion` du pas suivant
    /// ([`MoverParams::on_surface`]).
    pub ice: bool,
    /// La poussée du sol (`S + 0xA0`, `0x02026790`) : de combien l'objet touché a bougé
    /// pendant ce pas ; ajoutée à l'élan par `IntegrateMotion` au pas suivant.
    pub push: Vec3,
    /// Un bloc qui pousse a été touché (`monde + 0x8810` → `0x02025D2C`) : l'appelant le met en
    /// route ([`crate::arena::ArenaMotion::touch`]).
    pub lift: Option<usize>,
    /// Le drapeau `dmg` du bloc résultat (`monde + 0x8804`) lu après le suivi du sol
    /// (`0x020F9664`–`0x020F967C`), à ce pas : seulement si le Robo s'est posé (debout ou
    /// atterri), et c'est alors celui de l'objet que son fil à plomb a touché `[CRA][CONFIRMÉ
    /// EXP-038]` (code lu ; `stage015` : un Robo qui saute au-dessus de `msh_dmg1` ne prend
    /// pas de coup de lave). Le bloc lui-même est commun aux deux Robos et réécrit sans cesse
    /// (relevé 24 d'EXP-036), mais cette lecture-là suit toujours le fil à plomb du Robo.
    pub block_dmg: bool,
    /// La bulle a été arrêtée, au premier balayage du pas, par un objet `msh_dmg` (le flanc
    /// d'un pilier de feu) : `UpdateRobo` lit le drapeau `dmg` à ce moment-là (`0x020F8D74`)
    /// `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 24 : lecture jamais faite sans arrêt).
    pub wall_dmg: bool,
    /// Le Robo, en l'air, a heurté le contour de l'arène pendant ce pas (EXP-046) : la place et
    /// la direction d'un `KABE_HIT` à faire naître dans son carnet ([`Slid::wall_hit`] ;
    /// remis à `None` au début de chaque pas).
    ///
    /// [`Slid::wall_hit`]: crate::slide::Slid::wall_hit
    pub wall_hit: Option<(Vec3, Vec3)>,
}

/// Ce qu'un coup accepté a coupé pendant le pas du Robo : la machine à états, passée avant
/// l'ouverture de la boîte aux lettres, a déjà écrit l'animation de ce qui partait à ce pas-là,
/// et le jeu l'anime encore à ce pas `[CRA][CONFIRMÉ EXP-062]` (`cmd145`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    /// L'airdash en cours (son état est écrit à son départ, `0x020F5DF0`) : image 5211, état
    /// 26 et sursaut au même pas.
    pub airdash: Option<Airdash>,
    /// Un geste du pod en cours (son départ remet l'horloge à 0, `0x020F60E8`) : image 5505,
    /// horloge 0 et sursaut au même pas.
    pub podding: bool,
    /// Une visée de la bombe en cours (son départ remet l'horloge et le pivot à 0,
    /// `0x020F627C`) : image 5514, horloge 0 et sursaut au même pas.
    pub bombing: bool,
}

/// Ce qu'un pas de combat ([`Mover::step_fighting`]) rend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fought {
    /// Les réacteurs sont allumés à ce pas (cible `0x5000`, [`crate::jets::Jets::step`]) :
    /// airdash, double saut ou transformation (sous-états 5, 6, 7), tir en l'air pendant un tir
    /// en cours (1 ; `0x020FC00C`), visée de la bombe en l'air (2) `[CRA][code lu ; EXP-050]`.
    pub jets: bool,
    /// L'ordre donné au pistolet pendant ce pas (il fait ensuite son propre pas).
    pub order: Option<GunOrder>,
    /// L'appel fait à la bombe pendant ce pas (`0x020EA8DC`), à faire **dans** le pas du Robo,
    /// puis [`Mover::after_bomb_call`] (EXP-028).
    pub bomb: Option<BombCall>,
    /// La direction de la croix de ce pas (`0x020F4F8C`, au début d'`UpdateRobo`, **quel que
    /// soit le sous-état**), écrite dans le vecteur que lit la bombe (`0x0210A80C`, 2ᵉ argument
    /// d'`UpdateRobo`) : la poussée du curseur `[CRA][CONFIRMÉ EXP-028]` (film `pickup_bombe` :
    /// le curseur bouge dès le 2ᵉ pas de la bombe, pendant le délai du Robo).
    pub cursor_push: Vec3,
    /// Le Robo touché remet sa bombe à zéro (`0x020EA8C0` appelée de `0x020F8878`, juste
    /// après l'annulation du tir : les deux vont ensemble) : `Bomb::abort` (EXP-028, relevé 8).
    pub bomb_abort: bool,
    /// Ce que le Robo demande à son pod pendant ce pas (EXP-030), à faire par l'appelant
    /// avant le pas du pod.
    pub pod: Option<PodOrder>,
    /// Le regard imposé par la boîte aux lettres (départ ou relance d'un DOWN : face au coup),
    /// pour le chef d'orchestre (`hadron_sim::animation::Context::facing`).
    pub facing: Option<Vec3>,
    /// Le recul d'un sursaut qui commence à ce pas. « De face ou de dos » se juge sur le regard
    /// que la machine à états vient de choisir à ce pas (`sp + 0x13C`), que le chef d'orchestre
    /// ne calcule qu'après lui : l'appelant refait le jugement avec ce regard
    /// `[CRA][CONFIRMÉ EXP-062]` (`stage015`, image 4406 : touché en se mettant à marcher).
    pub flinch_recoil: Option<Vec3>,
    /// Le Robo tente la Fusion pure pendant ce pas (le stylet vient de toucher l'écran, au
    /// bout du tronc commun : `0x020F64D0`) : l'appelant appelle `Soul::try_activate`
    /// (EXP-032).
    pub soul: bool,
    /// Le Robo s'est déposé un coup de lave pendant ce pas ([`Mailbox::lava`]), dont la
    /// direction ([`Mover::lava_direction`]) est son regard **de fin de pas** (`sp + 0x13C`) :
    /// le chef d'orchestre ne le calcule qu'après ce pas ; l'appelant le range alors dans la
    /// boîte (`Mailbox::direction`) `[CRA][code lu ; CONFIRMÉ EXP-052]`. Faux quand la
    /// direction est déjà rangée, ou sans coup de lave.
    pub lava_takes_end_look: bool,
    /// Une balle de l'adversaire vient de mettre le Robo à terre depuis debout (coup de genre
    /// 1 ou 2, DOWN qui commence, `0x020F8818`–`0x020F8840`) : l'appelant éteint les balles du
    /// pistolet de ce Robo ([`Gun::quench`]) avant l'ordre d'annulation [`Fought::order`]
    /// `[CRA][code lu ; CONFIRMÉ EXP-046]`.
    pub quench: bool,
    /// L'attaque chargée vient de toucher (coup déposé, appel 7 de `RoboEffectSpawn`) :
    /// l'appelant fait naître un `HIDAN` au centre de l'adversaire, dans le carnet **de
    /// l'adversaire**, si le mode du combat (`[combat + 0x3C]`) n'est pas nul.
    pub charge_hit: bool,
    /// La ruée de l'attaque chargée laisse une trace (appel 8) : un `GUN_KABE_HIT` à cette
    /// place (les pieds du Robo `S + 0x70`, au début du pas), dans le carnet du Robo.
    pub charge_trail: Option<Vec3>,
    /// Un coup a été pris à ce pas (boîte non vide, coup non jeté) : la première chose que
    /// fait alors l'ouverture de la boîte est de remettre à 0 la charge du pod (`strh` en
    /// `0x020F836C`, `S + 0x3430`) `[CRA][CONFIRMÉ EXP-062]` (adversaire `sub116` : la charge
    /// de son pod, 7, tombe à 0 au coup reçu ; écrivain pris par un guet d'écriture).
    pub hit_taken: bool,
}

/// Les ordres de la machine à états d'un pas (avant la boîte aux lettres).
#[derive(Clone, Copy, Debug, Default)]
struct Orders {
    gun: Option<GunOrder>,
    bomb: Option<BombCall>,
    bomb_abort: bool,
    pod: Option<PodOrder>,
    soul: bool,
    charge_hit: bool,
    charge_trail: Option<Vec3>,
}

impl Orders {
    fn gun(order: Option<GunOrder>) -> Orders {
        Orders {
            gun: order,
            ..Orders::default()
        }
    }
}

/// Ce qu'il faut à un Robo pour ouvrir sa boîte aux lettres pendant son pas (EXP-022).
#[derive(Debug)]
pub struct Hits<'a> {
    /// Sa boîte aux lettres : les coups déposés depuis son pas précédent.
    pub mailbox: &'a mut Mailbox,
    /// Ses PV, son usure, son invulnérabilité.
    pub health: &'a mut Health,
    pub params: &'a ReactParams,
    /// Son regard pendant ce pas (`sp + 0x13C` d'`UpdateRobo`).
    pub look: Vec3,
    /// Au sol, en vue, sans reprise : le regard vers l'adversaire que la machine à états pose
    /// si le Robo marche à ce pas (`moving`) ; la boîte aux lettres, ouverte après la marche,
    /// lit alors celui-là ([`crate::animation::Animator::look_before_mail`]).
    pub moving_look: Option<Vec3>,
    /// Il voit l'adversaire (`S + 0`, la ligne de vue à l'entrée du pas) : choisit, dans
    /// plusieurs branches, la direction d'un coup de lave ([`Mover::lava_direction`]).
    pub sees: bool,
    /// Ce que l'arbitre impose aux coups (EXP-023).
    pub rules: react::Rules,
    /// En Fusion pure automatique quand l'autre Robo ne l'est pas : il ne prend pas les coups
    /// (`SoulAutoFusing` comparé pour les deux Robos, `0x020F8320`–`0x020F8348`)
    /// `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, cmd099, l'explosion de son propre pod
    /// déposée dans sa boîte fermée, image 12 004]`.
    pub auto_shield: bool,
}

/// Un Robo à l'entrée de son pas, tel que le lit le vecteur `sp + 0x148` d'`UpdateRobo`.
#[derive(Clone, Copy, Debug)]
struct Entry {
    /// L'élan à l'entrée (`S + 0x7C`) : la valeur de départ du vecteur (`0x020F5104`).
    velocity: Vec3,
    /// En l'air à l'entrée (`S + 1` = 2).
    airborne: bool,
    /// Le sous-état à l'entrée (`S + 4`), qui choisit la branche.
    state: EntryState,
    /// Vers l'adversaire, à plat, depuis nos pieds (`sp + 0x178`), comme le chef d'orchestre.
    to_enemy: Vec3,
    /// Un tir est en cours à l'entrée (`0x020FC00C`, avant le pas du pistolet).
    gun_busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryState {
    Free,
    Shooting,
    Bombing,
    Pausing,
    Podding,
    Airdash,
    Charging,
    Reacting,
}

impl Entry {
    fn of(mover: &Mover, target: Vec3, gun_busy: bool) -> Self {
        let p = mover.walker.position;
        let state = if mover.reaction.is_some() {
            EntryState::Reacting
        } else if mover.charging.is_some() {
            EntryState::Charging
        } else if mover.airdash.is_some() {
            EntryState::Airdash
        } else if mover.shooting.is_some() {
            EntryState::Shooting
        } else if mover.bombing.is_some() {
            EntryState::Bombing
        } else if mover.pausing.is_some() {
            EntryState::Pausing
        } else if mover.podding.is_some() {
            EntryState::Podding
        } else {
            EntryState::Free
        };
        Self {
            velocity: mover.walker.velocity,
            airborne: mover.walker.flag == 2,
            state,
            to_enemy: Vec3::new(target.x - p.x, Fx32::ZERO, target.z - p.z).normalize_or_up(),
            gun_busy,
        }
    }

    /// Les réacteurs sont-ils allumés par la branche de ce sous-état ([`Fought::jets`]) ?
    fn lights_jets(&self) -> bool {
        match self.state {
            EntryState::Airdash => true,
            EntryState::Shooting => self.airborne && self.gun_busy,
            EntryState::Bombing => self.airborne,
            _ => false,
        }
    }
}

/// Le tir côté Robo (`S + 4` = 1 ; EXP-019, relevé 5). `[CRA]` code lu (`0x020F6100`,
/// `0x020F6560`).
///
/// Image : une « bulle de tir ». Tant que le Robo y est, il n'écoute plus la croix : au sol,
/// il glisse avec la vitesse qu'il avait, puis s'arrête net pendant la vulnérabilité du
/// pistolet. Il en sort quand le pistolet a fini.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shooting {
    /// `S + 0x24` : pas restants avant le départ du pistolet (le délai de la fiche).
    pub countdown: i16,
    /// `[S + 0xD28]` : le Robo était en l'air quand B a été appuyé (tir « air »).
    pub airborne: bool,
}

/// La visée de la bombe côté Robo (`S + 4` = 2 ; EXP-028). `[CRA]` code lu (`0x020F61C4`,
/// `0x020F66C0`).
///
/// Image : le Robo se plante. Pendant un court délai (3 pas), il regarde l'adversaire ; puis il
/// guide le curseur avec la croix tant que R est tenu ; R relâché, il lance, et il redemande
/// le lancer à chaque pas jusqu'à la fin de la salve.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bombing {
    /// `S + 0x24` : pas de délai restants (`cmn001 + 0x02` au départ).
    pub countdown: i16,
    /// `S + 0x22` : le délai de départ.
    pub total: i16,
}

/// La pause qui suit la salve d'une bombe de type 2 (`fiche + 0x97`, `BM_HADRON`), côté Robo
/// (`S + 4` = 3, gestionnaire `0x020F69AC`–`0x020F6A40`) `[CRA][CONFIRMÉ EXP-037]` (code lu ;
/// film `bomb037`) : un décompte de `cmn001 + 0x32` pas (38), sans commandes ; au sol, le Robo
/// ne bouge pas ; en l'air, il garde sa descente.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pausing {
    /// `S + 0x24` : pas restants.
    pub countdown: i16,
    /// `S + 0x22` : la durée de départ.
    pub total: i16,
    /// Le corps a `body + 0x1FA` = 2 (`UG_05`) : l'état 25 pendant la pause.
    pub air_body: bool,
}

/// Le geste du pod, côté Robo (`S + 4` = 4, `0x020F6A44`, EXP-030) : un minuteur de quelques
/// pas (`cmn001 + 0x04`, 3) ; le pod part au premier.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Podding {
    /// `S + 0x24` : pas restants.
    pub countdown: i16,
    /// `S + 0x22` : le minuteur de départ.
    pub total: i16,
    /// Pas un champ du jeu : un pod de type 2 (`PO_HADRON`), qui arrête le Robo à l'entrée du
    /// geste (EXP-037).
    pub hadron: bool,
}

/// Ce que le Robo demande à son pod pendant un pas (EXP-030) ; l'appelant le fait, avant le
/// pas du pod.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PodOrder {
    /// L tenu, pod à charge : la charge monte d'un cran ([`Pod::charge_step`]) ; `restart` :
    /// L vient d'être appuyé, elle repart d'abord de 0.
    Charge { restart: bool },
    /// Le geste commence : la croix de ce pas est gardée dans le pod ([`Pod::ready`]) ;
    /// `reset_charge` : pod sans charge, sa charge est remise à 0.
    Ready { cross: Vec3, reset_charge: bool },
    /// Premier pas du geste : le lancer ([`Pod::launch`]) dans `direction`.
    Launch { direction: Vec3, air: bool },
}

impl Mover {
    /// Ce que le jeu range dans `S + 0x24` : le décompte du tir pendant celui-ci, la
    /// préparation de l'airdash pendant celle-ci, sinon la reprise à l'atterrissage.
    pub fn countdown(&self) -> i16 {
        if let Some(reaction) = self.reaction {
            return reaction.timer().left;
        }
        if let Some(shooting) = self.shooting {
            return shooting.countdown;
        }
        if let Some(bombing) = self.bombing {
            return bombing.countdown;
        }
        if let Some(pausing) = self.pausing {
            return pausing.countdown;
        }
        if let Some(podding) = self.podding {
            return podding.countdown;
        }
        if let Some(charging) = self.charging {
            return charging.left;
        }
        match self.airdash {
            Some(a) => a.prep_left,
            None => self.vertical.landing_lag,
        }
    }

    /// Un pas sur un sol plat, sans obstacle (à la hauteur `params.jump.floor`). `pad` = la
    /// lecture vue par ce pas ; `camera_angle` comme pour [`Walker::step`] ; `target` = la
    /// position de l'adversaire (`[S + 0x100]`), vers qui part un airdash lancé sans
    /// direction.
    pub fn step(&mut self, pad: Pad, camera_angle: Angle, target: Vec3, params: &MoverParams) {
        self.step_with(
            pad,
            camera_angle,
            target,
            params,
            None,
            None,
            None,
            None,
            None,
            None,
        );
    }

    /// Un pas dans une vraie arène : comme [`Mover::step`], puis le glissement contre le
    /// décor et le suivi du sol, dans l'ordre d'`UpdateRobo` (EXP-018, relevés 4 et 5). Le
    /// sol plat de `params.jump.floor` n'est plus utilisé.
    pub fn step_in(
        &mut self,
        pad: Pad,
        camera_angle: Angle,
        target: Vec3,
        params: &MoverParams,
        terrain: &Terrain,
    ) {
        self.step_with(
            pad,
            camera_angle,
            target,
            params,
            Some(terrain),
            None,
            None,
            None,
            None,
            None,
        );
    }

    /// Comme [`Mover::step_in`], avec un pistolet : B lance un tir (EXP-019, relevé 5). Rend
    /// l'ordre que le Robo donne à son pistolet pendant ce pas ; le pistolet fait ensuite son
    /// propre pas (`UpdateRobo` passe avant `UpdateGun`).
    ///
    /// Tir au sol et tir en l'air ; pendant la reprise à l'atterrissage, le Robo annule le tir
    /// de son pistolet à chaque pas. `charge` : l'attaque chargée (X, EXP-031) ; `None` : X ne
    /// fait rien.
    #[allow(clippy::too_many_arguments)]
    pub fn step_armed(
        &mut self,
        pad: Pad,
        camera_angle: Angle,
        target: Vec3,
        params: &MoverParams,
        terrain: &Terrain,
        gun: (&Gun, &GunParams),
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
        charge: Option<ChargeInput<'_>>,
    ) -> Fought {
        self.step_with(
            pad,
            camera_angle,
            target,
            params,
            Some(terrain),
            Some(gun),
            bomb,
            pod,
            None,
            charge,
        )
    }

    /// Comme [`Mover::step_armed`] (le pistolet est facultatif : celui de l'adversaire de
    /// l'arène de test est factice), et le Robo ouvre sa boîte aux lettres (EXP-022) : il paie
    /// les coups reçus et y réagit. `charge` : de quoi faire l'attaque chargée (X, EXP-031) ;
    /// `None` : X ne fait rien.
    #[allow(clippy::too_many_arguments)]
    pub fn step_fighting(
        &mut self,
        pad: Pad,
        camera_angle: Angle,
        target: Vec3,
        params: &MoverParams,
        terrain: &Terrain,
        gun: Option<(&Gun, &GunParams)>,
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
        hits: Hits<'_>,
        charge: Option<ChargeInput<'_>>,
    ) -> Fought {
        self.step_with(
            pad,
            camera_angle,
            target,
            params,
            Some(terrain),
            gun,
            bomb,
            pod,
            Some(hits),
            charge,
        )
    }

    /// Un pas, dans l'ordre d'`UpdateRobo` :
    /// 1. la machine à états : la réaction en cours, ou les commandes (tir, airdash, saut,
    ///    marche), qui préparent l'élan et le font avancer ;
    /// 2. la boîte aux lettres (`0x020F823C`–`0x020F8B40`), qui peut remplacer l'élan par un
    ///    recul : le Robo avance alors de ce recul seul, depuis sa position de début de pas ;
    /// 3. le glissement contre le décor et le suivi du sol.
    #[allow(clippy::too_many_arguments)]
    fn step_with(
        &mut self,
        pad: Pad,
        camera_angle: Angle,
        target: Vec3,
        params: &MoverParams,
        terrain: Option<&Terrain>,
        gun: Option<(&Gun, &GunParams)>,
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
        hits: Option<Hits<'_>>,
        mut charge: Option<ChargeInput<'_>>,
    ) -> Fought {
        // Le sol vu à la fin du pas d'avant : réglages de la glace, poussée du sol.
        let surfaced;
        let params = if self.surface.ice || self.surface.push.is_nonzero() {
            surfaced = params.on_surface(&self.surface);
            &surfaced
        } else {
            params
        };
        let before = self.walker.position;
        // Ce que lit le vecteur `sp + 0x148` d'`UpdateRobo` (direction d'un coup de lave,
        // EXP-049) : l'élan et le sous-état à l'entrée du pas.
        let entry = Entry::of(self, target, gun.is_some_and(|(gun, _)| gun.is_busy()));
        let was_charging = self.charging.is_some();
        let mut facing = None;
        let mut flinch_recoil = None;
        let mut hits = hits;
        let mut orders = Orders::default();
        self.halted_speed = None;
        self.cut_recovery = None;
        self.cut = Cut::default();
        self.down_flag = false;
        self.closed_flag = false;
        self.charge_flag = false;
        self.rush_flag = false;
        self.show_flags = 0;
        self.soiling = Soiling::default();
        self.sounds = StepSounds::default();
        // Le choc contre le contour est celui de ce pas seulement (posé par `collide`).
        self.surface.wall_hit = None;
        orders.gun = match (self.reaction, hits.as_mut()) {
            (None, _) => {
                orders = self.control(
                    pad,
                    camera_angle,
                    target,
                    params,
                    terrain.is_none(),
                    gun,
                    bomb,
                    pod,
                    charge.as_mut(),
                );
                // Le pas qui finit l'attaque est compté (charge avant ce pas) : sa fin
                // (`0x020F7BDC`, sous-état remis à 0) passe par la pose du bit `0x20`
                // (`0x020F7C38`) `[CRA][code lu]`.
                self.charge_flag = self.charging.is_some() || was_charging;
                orders.gun
            }
            // Le dernier coup reçu reste dans la boîte vidée : ses `+0x24` (sursaut) et
            // `+0x2E` (DOWN) pèsent la gravité.
            (Some(Reaction::Flinch(timer)), hits) => {
                let weight = hits.map_or(0x100, |h| h.mailbox.hit_24);
                self.flinch_step(timer, weight, params);
                None
            }
            (Some(Reaction::Down(down)), Some(hits)) if down.long => {
                let wish = wish_direction(pad.held, camera_angle).unwrap_or(Vec3::ZERO);
                self.lava_down_step(down, wish, hits.health, hits.params, params);
                None
            }
            (Some(Reaction::Down(down)), Some(hits)) => {
                let weight = hits.mailbox.hit_2e;
                self.down_step(down, weight, pad.held, hits.health, hits.params, params);
                self.down_flag = matches!(self.reaction, Some(Reaction::Down(_)));
                None
            }
            (Some(Reaction::GetUp(timer)), Some(hits)) => {
                self.get_up_step(timer, hits.health, hits.params, params);
                None
            }
            (Some(Reaction::Down(_) | Reaction::GetUp(_)), None) => {
                panic!("un Robo à terre ouvre sa boîte à chaque pas (step_fighting)")
            }
        };
        let mut quench = false;
        let mut hit_taken = false;
        if let Some(hits) = hits.as_mut() {
            // « Ne prend pas le coup » (`0x020F8380`–`0x020F83C8`) : sa garde (`S + 9`) ; la
            // phase de l'attaque chargée marquée dans `body + 0x270` (bits 0 à 2, celle où il
            // rougeoie) `[CRA][code lu : H-040]` ; un airdash à dessin figé, élan parti, contre
            // une balle (genre 1 ou 2).
            // Puis la Fusion pure automatique chez lui et pas chez l'autre (`Hits::auto_shield`).
            let guarded = hits.health.tick();
            let charge_closed = match (self.charging, charge.as_ref()) {
                (Some(c), Some(input)) => match (c.air, input.air_params) {
                    (true, Some(air)) => air.glows(c.phase),
                    _ => input.params.glows(c.phase),
                },
                _ => false,
            };
            let frozen_dash = self.airdash.is_some() && params.airdash.frozen_rush;
            let dash_closed =
                frozen_dash && matches!(hits.mailbox.kind, 1 | 2) && self.countdown() < 1;
            let invulnerable = guarded || charge_closed || dash_closed || hits.auto_shield;
            hit_taken = hits.mailbox.kind != 0 && !invulnerable;
            self.closed_flag = invulnerable || frozen_dash;
            // À terre ou debout : l'état **après** la machine à états de ce pas.
            let lying = match self.reaction {
                Some(Reaction::Down(down)) => Some(down),
                _ => None,
            };
            // Le genre du coup, lu avant que l'ouverture vide la boîte.
            let blow = hits.mailbox.kind;
            let hp_before = hits.health.hp;
            let outcome = react::open(
                hits.mailbox,
                hits.health,
                hits.params,
                invulnerable,
                match hits.moving_look {
                    Some(to_enemy) if self.walker.speed.raw() > 0 => to_enemy,
                    _ => hits.look,
                },
                lying,
                hits.rules,
            );
            // Chaque PV perdu salit toutes les pièces d'autant (`SoilRobo` genre 0, juste après
            // `PV −= dégâts`, debout comme à terre) ; un DOWN de lave qui commence ou repart,
            // de 3 600 en plus (hors du KO).
            self.soiling.all += (hp_before - hits.health.hp).max(0);
            if let ReactOutcome::Down { down, .. } = outcome
                && down.long
                && !hits.rules.spared
            {
                self.soiling.all += LAVA_SOIL;
            }
            if outcome.cancels_gun() {
                // Un tir parti à ce même pas (la machine à états passe avant la lecture du
                // coup) part quand même, puis est annulé : les deux appels se suivent
                // `[CRA][CONFIRMÉ EXP-073]` (le rêve entier, tour 559 : tir en l'air puis coup
                // absorbé, la descente part au pas suivant).
                orders.gun = Some(match orders.gun {
                    Some(GunOrder::Start(kind)) => GunOrder::StartThenCancel(kind),
                    _ => GunOrder::Cancel,
                });
                orders.bomb_abort = true;
            }
            // Mis à terre depuis debout par une balle (genre 1 ou 2) : ses propres balles
            // s'éteignent (`0x020F8818`–`0x020F8840`, avant l'annulation `0x020F886C`).
            quench = matches!(
                outcome,
                ReactOutcome::Down {
                    relaunch: false,
                    ..
                }
            ) && matches!(blow, 1 | 2);
            // À la fin d'`UpdateRobo` (`0x020F97E0`–`0x020F9824`) : la boîte est « ouverte »
            // (`+0x00` = 1) si le Robo prend les coups à ce pas, 0 s'il les jette ; le
            // pistolet de l'adversaire s'en sert au pas suivant.
            hits.mailbox.open = u8::from(!invulnerable);
            match outcome {
                ReactOutcome::Flinch { timer, velocity } => {
                    self.launch(Reaction::Flinch(timer), velocity, before);
                    flinch_recoil = Some(velocity);
                }
                ReactOutcome::Down {
                    down,
                    velocity,
                    facing: toward,
                    ..
                } => {
                    self.launch(Reaction::Down(down), velocity, before);
                    facing = Some(toward);
                }
                ReactOutcome::Nothing | ReactOutcome::Absorbed => {}
            }
        }
        if let Some(terrain) = terrain {
            self.collide(terrain, before, params);
        }
        // Le coup de lave, à la fin d'`UpdateRobo` (`0x020F9858`–`0x020F98D8`) : le drapeau `dmg`
        // de l'objet qui a arrêté la bulle au premier balayage (`0x020F8D74`), OU celui du bloc
        // après le suivi du sol (pas lu pendant un airdash, `0x020F94A0`) ; ni pour un corps
        // `steady`, ni pendant un DOWN de lave (`S + 4` = 11) `[CRA][CONFIRMÉ EXP-036]`
        // (relevés 16 et 24). Le coup part dans la boîte du Robo lui-même ; il l'ouvrira au pas
        // suivant. Les airdashes sont rendus (`S + 3`).
        let mut lava_takes_end_look = false;
        if let (Some(hits), Some(_)) = (hits.as_mut(), terrain) {
            let dmg = self.surface.wall_dmg || (self.airdash.is_none() && self.surface.block_dmg);
            let lava_down = matches!(self.reaction, Some(Reaction::Down(down)) if down.long);
            if dmg && !hits.params.steady && !lava_down {
                // Vecteur nul : le regard de fin de pas, que l'appelant rangera ; d'ici là, le
                // regard d'entrée tient la place.
                let direction = self.lava_direction(&entry, hits.look, hits.sees);
                lava_takes_end_look = direction.is_none();
                hits.mailbox
                    .lava(&hits.params.lava, direction.unwrap_or(hits.look));
                self.airdashes = params.airdash.count;
            }
        }
        // La fin d'`UpdateRobo` pour le combo : la marque DOWN à chaque pas à terre (`S + 4` =
        // 10 ou 11, `0x020F98E8`–`0x020F9910`), puis le décompte (`0x020F9CBC`)
        // `[CRA][code lu]`.
        if let Some(hits) = hits.as_mut() {
            if matches!(self.reaction, Some(Reaction::Down(_))) {
                hits.health.combo.mark(crate::combo::MARK_DOWN);
            }
            hits.health.combo.tick();
        }
        Fought {
            order: orders.gun,
            bomb: orders.bomb,
            cursor_push: wish_direction(pad.held, camera_angle).unwrap_or(Vec3::ZERO),
            bomb_abort: orders.bomb_abort,
            pod: orders.pod,
            facing,
            flinch_recoil,
            soul: orders.soul,
            lava_takes_end_look,
            jets: entry.lights_jets(),
            quench,
            charge_hit: orders.charge_hit,
            charge_trail: orders.charge_trail,
            hit_taken,
        }
    }

    /// Après l'appel de la bombe demandé par ce pas (`Fought::bomb`, fait par l'appelant) : à
    /// la fin de la salve (décompte entre obus `bombe + 0x0A` < 0), le Robo sort de la visée
    /// (`0x020F673C`–`0x020F67B8`) `[CRA]` code lu. Une bombe de type 2 (`fiche + 0x97`,
    /// `BM_HADRON`) l'envoie en pause (sous-état 3, [`Pausing`], `cmn001 + 0x32` pas,
    /// `0x020F67BC`–`0x020F67D8`) `[CRA][CONFIRMÉ EXP-037]` ; les autres, au sous-état 0.
    pub fn after_bomb_call(
        &mut self,
        call: BombCall,
        bomb: &Bomb,
        bomb_params: &BombParams,
        params: &MoverParams,
        air_body: bool,
    ) {
        // Le gestionnaire du sous-état de la visée seul : un lancer pendant l'élan de la
        // transformation (sous-état 7, `0x020F70D8`–`0x020F7400`) ne passe pas par cette sortie,
        // et le vol continue `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, cmd099 et cmd118,
        // la bombe de Hadron lancée en vol, images 11 845 et 22 229]`.
        if let BombCall::Throw { .. } = call
            && bomb.shell_wait < 0
            && self.bombing.is_some()
        {
            self.bombing = None;
            if bomb_params.class == 2 {
                let total = params.hadron_bomb_pause;
                self.pausing = Some(Pausing {
                    countdown: total,
                    total,
                    air_body,
                });
            }
        }
    }

    /// Les commandes d'un pas sans réaction en cours : tir, airdash, saut, marche. Chaque
    /// chemin prépare l'élan et fait avancer le Robo (`IntegrateMotion`). `flat_floor` : sol
    /// plat de `params.jump.floor`, sans décor (sinon, le suivi du sol décide des atterrissages).
    #[allow(clippy::too_many_arguments)]
    fn control(
        &mut self,
        pad: Pad,
        camera_angle: Angle,
        target: Vec3,
        params: &MoverParams,
        flat_floor: bool,
        gun: Option<(&Gun, &GunParams)>,
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
        charge: Option<&mut ChargeInput<'_>>,
    ) -> Orders {
        if let (Some(shooting), Some((gun, gun_params))) = (self.shooting, gun) {
            return Orders::gun(self.shooting_step(shooting, gun, gun_params, params));
        }
        let wish = wish_direction(pad.held, camera_angle).unwrap_or(Vec3::ZERO);
        if let (Some(bombing), Some((bomb, _))) = (self.bombing, bomb) {
            return self.bombing_step(bombing, pad, bomb, params);
        }
        if let Some(pausing) = self.pausing {
            self.pausing_step(pausing, params);
            return Orders::default();
        }
        if let Some(podding) = self.podding {
            return self.podding_step(podding, pod, target, params);
        }
        if let Some(charging) = self.charging {
            let input = charge.expect("une attaque chargée en cours reçoit ses entrées");
            return self.charging_step(charging, target, input, params);
        }
        if let Some(airdash) = self.airdash {
            return self.airdash_step(
                airdash, wish, target, params, flat_floor, pad, gun, bomb, pod,
            );
        }
        let was_airborne = self.vertical.airborne;
        if was_airborne && self.vertical.recovering && self.vertical.landing_lag > 0 {
            return Orders::gun(
                self.airborne_recovery_step(params, flat_floor, pad, gun, bomb, pod),
            );
        }
        if was_airborne && self.airdashes > 0 && pad.pressed.contains(Buttons::A) {
            self.start_airdash(wish, target, params);
        }
        // En l'air : B peut lancer un tir (si l'airdash ne vient pas de partir). Le Robo
        // s'arrête net : ni gravité ni contrôle en l'air dans ce pas, élan nul (relevé 5,
        // pas 4677) ; `IntegrateMotion` (drapeau 2) n'avance donc de rien.
        // Sinon (B non appuyé), R peut lancer la visée de la bombe, avec le même arrêt net
        // (`0x020F6280`–`0x020F6290` : élan entier, vertical compris, et vitesse à 0).
        // Le pod (EXP-030) : la charge passe avant tout le reste du tronc commun ; L (sans
        // charge) après la bombe. Il n'arrête rien : le pas continue comme un pas en l'air
        // (le jeu fait le contrôle en l'air et la gravité **avant** le tronc commun).
        let mut pod_order = None;
        // Le toucher (EXP-032) : examiné **en dernier** dans le tronc commun (charge du pod, B,
        // R, L, X, puis `0x020F64D0`), seulement si aucun de ces chemins n'a été pris ; sauté
        // pendant une reprise, comme tout le tronc `[CRA]` code lu ; vu au sol et en l'air
        // `[CRA][CONFIRMÉ EXP-032]` (relevé 3).
        let mut soul = false;
        // Le tronc des commandes est passé (pour `show_flags`).
        let mut trunk = was_airborne && self.airdash.is_none();
        if was_airborne && self.airdash.is_none() {
            pod_order = self.try_charge(pad, pod, wish, params);
            let b_path = pad.pressed.contains(Buttons::B) && !pad.pressed.contains(Buttons::SELECT);
            if pod_order.is_some() {
                // Charge, ou relâchement de la charge : ni B, ni R, ni L dans ce pas.
            } else if b_path {
                if let Some((gun, gun_params)) = gun {
                    let order = self.try_shoot(pad, gun, gun_params);
                    if self.shooting.is_some() {
                        self.vertical.vy = Fx32::ZERO;
                        return Orders::gun(order);
                    }
                }
            } else {
                if let Some((bomb, bomb_params)) = bomb
                    && let Some(call) = self.try_bomb(pad, bomb, bomb_params)
                {
                    self.walker.velocity = Vec3::ZERO;
                    self.walker.speed = Fx32::ZERO;
                    self.vertical.vy = Fx32::ZERO;
                    return Orders {
                        bomb: Some(call),
                        ..Orders::default()
                    };
                }
                pod_order = self.try_pod(pad, pod, wish, params);
                // X en l'air (`0x020F638C`, le même chemin qu'au sol) : rien, sauf pour un corps
                // à `body + 0x1FA` = 2 (`UG_05`), qui lance l'attaque chargée de la fiche
                // `cmn001 + 0x84` (`0x020F63BC`–`0x020F63D8`) `[CRA][CONFIRMÉ EXP-037]` (code
                // lu ; film `body_UG_05`). Le pas en l'air continue (contrôle et gravité sont
                // passés avant le tronc commun) ; l'attaque commence au pas suivant. Puis le
                // toucher (`0x020F64D0`), si ni geste du pod ni X.
                if self.podding.is_none()
                    && pad.pressed.contains(Buttons::X)
                    && let Some(input) = &charge
                    && let Some(air) = input.air_params
                {
                    self.charging = Some(Charge::start_air(self.walker.position, target, air));
                    self.soiling.body += i32::from(params.soil.air_charge);
                    // Le son de l'attaque chargée, au sol comme en l'air (`0x020F6494`).
                    self.sounds.push(RoboSound::Body3);
                }
                soul = self.podding.is_none() && !pad.pressed.contains(Buttons::X) && pad.touched;
            }
        }
        // Un pod de type 2 qui part en l'air (EXP-037, `pod041`) : élan nul, et ni gravité ni
        // mouvement vertical à ce pas (le jeu garde la hauteur ; la descente du geste suit).
        let hadron_aloft =
            was_airborne && pod_order.is_some() && self.podding.is_some_and(|p| p.hadron);
        // L'atterrissage du pas d'avant, que la branche au sol change en reprise : son léger
        // sans supplément de reprise (`S + 0x26` < 1, `0x020F5270`), lourd sinon
        // (`0x020F5254`).
        if !hadron_aloft
            && !self.vertical.airborne
            && self.vertical.landed.is_some_and(|i| i.raw() > 0)
        {
            self.sounds.push(if self.vertical.lag_bonus < 1 {
                RoboSound::LandLight
            } else {
                RoboSound::LandHeavy
            });
        }
        // La hauteur avant le pas vertical : un tir parti au pas du saut l'annule (plus bas).
        let y_before = self.vertical.y;
        let recovering = if hadron_aloft {
            false
        } else if flat_floor {
            self.vertical.step(pad, &params.jump)
        } else {
            self.vertical.advance(pad, &params.jump)
        };
        // Chaque pas où la reprise décompte, le Robo annule le tir de son pistolet
        // (`0x020F5B60`, relevé 5 : pas 4755 et 4757). Un pistolet libre n'en est pas changé.
        let mut order = recovering.then_some(GunOrder::Cancel);
        let mut bomb_call = None;
        // Au pas du saut : la vitesse au sol que l'animation lit (voir plus bas).
        let mut jump_speed = None;
        let w = &mut self.walker;
        if was_airborne {
            // En l'air : contrôle en l'air, puis avancer (drapeau 2). À l'atterrissage, le
            // drapeau passe à 1 et les airdashes sont rendus.
            air_control(&mut w.velocity, wish, &params.air);
            // La vitesse au sol est remise à 0 à chaque pas en l'air (`0x020F5F8C`,
            // EXP-018 relevé 6). Après un saut, elle l'est déjà ; mais un Robo qui quitte un
            // bord en marchant la garderait, et glisserait à l'atterrissage au lieu de
            // s'immobiliser pendant la reprise.
            w.speed = Fx32::ZERO;
            w.position.x += w.velocity.x;
            w.position.z += w.velocity.z;
            if !self.vertical.airborne {
                w.flag = 1;
                self.airdashes = params.airdash.count;
            }
        } else if self.vertical.airborne {
            // Le pas du saut : le virage a encore lieu (il vient avant le départ du saut dans
            // `UpdateRobo`, relevé 16), puis la vitesse au sol tombe à 0 ; l'élan horizontal est
            // gardé.
            let walk = &params.walk;
            if !recovering && turn(&mut w.direction, &mut w.speed, wish, &walk.turn) {
                w.speed = ground_speed(w.speed, wish, walk.max_speed, walk.accel);
            }
            // L'animation du sol de ce pas lit la vitesse **avant** sa remise à 0, comme au
            // départ de la visée de la bombe `[CRA][CONFIRMÉ EXP-037]` (balayage, films
            // `body_AB_01` et `leg_leg009` : saut en reculant, état 2 ou 3 et horloge avancée
            // de la vitesse freinée, 4 257 × 1,75 ; avant, nous lisions 0 : état 5).
            jump_speed = Some(w.speed);
            w.speed = Fx32::ZERO;
            w.flag = 2;
            // Le départ du saut rend les airdashes (`0x020F59D0`, `AirdashRefillAAt`) : sans
            // effet après un atterrissage (déjà rendus), mais un Robo qui saute en sortant de
            // son dé (0 airdash) les retrouve `[CRA][CONFIRMÉ EXP-062]`.
            self.airdashes = params.airdash.count;
            // Le son du saut (`0x020F5B24`).
            self.sounds.push(RoboSound::Body1);
            // Le tronc commun des commandes passe aussi au pas du saut, le Robo déjà « en
            // l'air » (`S + 1` = 2, lu après le départ du saut) : B y lance un **tir en l'air**,
            // qui met l'élan entier à 0, vertical compris (`0x020F6124`) ; le saut est annulé
            // et le Robo reste à sa place `[CRA][CONFIRMÉ EXP-062]` (A et B appuyés ensemble en
            // marchant).
            // Sinon (B non appuyé), R y lance la visée de la bombe, avec le même arrêt net
            // (`BombAimStopAt`) `[CRA][CONFIRMÉ EXP-062]` (haut + A + R : film `cmd145`).
            // Le reste du tronc, comme en l'air : la charge du pod d'abord, qui le prend en
            // entier (le saut continue) `[CRA][CONFIRMÉ EXP-062]` (adversaire `sub116`, `pod039`,
            // L tenu en sortant de son dé) ; après la bombe, L sans charge, X (l'attaque en
            // l'air des seuls corps qui en ont une) et le toucher `[CRA][code lu]`.
            trunk = true;
            pod_order = self.try_charge(pad, pod, wish, params);
            let b_path = pad.pressed.contains(Buttons::B) && !pad.pressed.contains(Buttons::SELECT);
            if pod_order.is_some() {
            } else if b_path {
                if let Some((gun, gun_params)) = gun {
                    let started = self.try_shoot(pad, gun, gun_params);
                    if self.shooting.is_some() {
                        order = started;
                        self.vertical.vy = Fx32::ZERO;
                        self.vertical.y = y_before;
                    }
                }
            } else {
                if let Some((bomb, bomb_params)) = bomb
                    && let Some(call) = self.try_bomb(pad, bomb, bomb_params)
                {
                    bomb_call = Some(call);
                    self.walker.velocity = Vec3::ZERO;
                    self.walker.speed = Fx32::ZERO;
                    self.vertical.vy = Fx32::ZERO;
                    self.vertical.y = y_before;
                }
                if bomb_call.is_none() {
                    pod_order = self.try_pod(pad, pod, wish, params);
                    // Le pod de Hadron (type 2) arrête le Robo tout de suite, comme la bombe :
                    // le saut qui partait est annulé, le Robo reste à sa hauteur d'avant
                    // `[CRA][CONFIRMÉ EXP-074 : hadron18, cmd118, A et L dans le même pas,
                    // image 22 012]`.
                    if pod_order.is_some() && pod.is_some_and(|(_, p)| p.class == 2) {
                        self.vertical.y = y_before;
                    }
                    if self.podding.is_none()
                        && pad.pressed.contains(Buttons::X)
                        && let Some(input) = &charge
                        && let Some(air) = input.air_params
                    {
                        self.charging = Some(Charge::start_air(self.walker.position, target, air));
                        self.soiling.body += i32::from(params.soil.air_charge);
                        self.sounds.push(RoboSound::Body3);
                    }
                    soul =
                        self.podding.is_none() && !pad.pressed.contains(Buttons::X) && pad.touched;
                }
            }
            if self.shooting.is_none() && bomb_call.is_none() {
                let w = &mut self.walker;
                w.position.x += w.velocity.x;
                w.position.z += w.velocity.z;
            }
        } else {
            // Au sol : B peut lancer un tir. Le virage et la vitesse de ce pas ont lieu
            // normalement (relevé 5, pas 4548) ; l'élan est remis à 0 avant `IntegrateMotion`.
            // Pendant la reprise, B est **ignoré** `[CRA][CONFIRMÉ]` (intermède rattrapage
            // L0, film `pickup_reprise` : B lu pendant des reprises de 8, 13 et 16 pas, après
            // un saut ou un airdash ; le pistolet reste au repos, aucun tir n'est différé) :
            // seule l'annulation de la reprise part.
            // Mais une reprise qui **s'achève** pendant ce pas laisse passer B : après la
            // branche de la reprise (décompte), le tronc commun `0x020F5F94` teste B dès que
            // `S + 0x24 ≤ 0` `[CRA][CONFIRMÉ EXP-025]` (relevé 3 : `TF_01`, reprise d'un pas
            // après un petit saut, B lu juste avant ; tir parti, `S + 0x24` = délai 3). Le jeu
            // annule alors le tir du pistolet (libre), puis le lance.
            let lag_over = !recovering || self.vertical.landing_lag <= 0;
            trunk = lag_over;
            // B d'abord (`0x020F6100`) : B tout juste appuyé (sans Select) prend le chemin du
            // pistolet, même occupé ; sinon, R peut lancer la visée de la bombe (`0x020F61C4`).
            // Avant B : la charge du pod (`0x020F5FA0`), qui prend tout le tronc commun.
            // Après la bombe : L (`0x020F62CC`). Le pod n'arrête pas le Robo.
            let b_path = pad.pressed.contains(Buttons::B) && !pad.pressed.contains(Buttons::SELECT);
            if lag_over {
                pod_order = self.try_charge(pad, pod, wish, params);
            }
            if pod_order.is_some() {
                // Charge, ou relâchement de la charge : ni B, ni R, ni L dans ce pas.
            } else if lag_over && b_path {
                if let Some((gun, gun_params)) = gun
                    && let Some(started) = self.try_shoot(pad, gun, gun_params)
                {
                    order = Some(started);
                }
            } else if lag_over {
                if let Some((bomb, bomb_params)) = bomb {
                    bomb_call = self.try_bomb(pad, bomb, bomb_params);
                }
                if bomb_call.is_none() {
                    pod_order = self.try_pod(pad, pod, wish, params);
                }
                // X (`0x020F638C`), si L n'a pas lancé de geste (L non appuyé, ou pod refusé) :
                // l'attaque chargée (EXP-031). Au sol seulement ; en l'air, seuls les corps à
                // `body + 0x1FA` = 2 (`UG_05`) ont une attaque, lancée plus haut (EXP-037, point H).
                if bomb_call.is_none()
                    && self.podding.is_none()
                    && pad.pressed.contains(Buttons::X)
                    && let Some(input) = &charge
                {
                    self.charging = Some(Charge::start(self.walker.position, target, input.params));
                    self.sounds.push(RoboSound::Body3);
                }
                // Au bout du tronc commun : le toucher, si ni geste du pod ni X.
                soul = bomb_call.is_none()
                    && self.podding.is_none()
                    && !pad.pressed.contains(Buttons::X)
                    && pad.touched;
            }
            // Le virage et la vitesse du pas ont lieu ; la visée qui commence remet ensuite
            // vitesse et élan à 0 (`0x020F6280`–`0x020F6290`), avant `IntegrateMotion` ;
            // l'attaque chargée, la vitesse seule (l'élan est gardé, drapeau 2) ; le geste d'un
            // pod de type 2 qui commence, comme la visée (EXP-037).
            let hadron_pod = pod_order.is_some() && self.podding.is_some_and(|p| p.hadron);
            let halt = if bomb_call.is_some() || hadron_pod {
                Halt::Bomb
            } else if self.charging.is_some() {
                Halt::Charge
            } else {
                Halt::No
            };
            // Au sol aussi, la gravité d'un pas entre dans l'élan **avant** `IntegrateMotion`
            // (élan vertical 0 au début du tour, −gravité à l'entrée) ; `IntegrateMotion` le
            // couche sur le sol : sur une pente, une part de la gravité devient une glissade
            // horizontale `[CRA][CONFIRMÉ EXP-036]` (relevé 15 : entrées d'`IntegrateMotion`
            // dans `stage013`, y = −1 202 à chaque pas au sol ; sur un sol plat, rien ne
            // change). Le vertical (`self.vertical`) reste à 0 : il est repris après.
            self.walker.velocity.y -= params.jump.gravity;
            let speed = self
                .walker
                .ground_step_halting(wish, recovering, &params.walk, halt);
            self.halted_speed = (halt != Halt::No).then_some(speed);
            // La hauteur et l'élan vertical que laisse `IntegrateMotion` sont gardés : la
            // poussée du sol (`S + 0xA0`, un bloc qui bouge) y entre, et un Robo qui quitte le
            // bloc en marchant descend de son dernier déplacement et garde cet élan
            // `[CRA][CONFIRMÉ EXP-047]` (`push_shots.lua`, `stage014` : −1 102 à l'image 5229,
            // élan −1 102 puis −2 304). Posé, le suivi du sol recolle de toute façon le Robo
            // au sol, élan vertical nul.
            self.vertical.y = self.walker.position.y;
            self.vertical.vy = self.walker.velocity.y;
        }
        if jump_speed.is_some() {
            self.halted_speed = jump_speed;
        }
        // Les actions possibles : prêt (en l'air, ou hors reprise au sol), puis l'issue du
        // tronc : une action partie les efface, aucune les complète.
        if was_airborne || !recovering {
            self.show_flags = SHOW_READY;
        }
        let started = self.shooting.is_some()
            || self.bombing.is_some()
            || self.podding.is_some()
            || self.charging.is_some();
        if started {
            self.show_flags = 0;
        } else if trunk && pod_order.is_none() && trunk_idle(pad, bomb, pod) {
            self.show_flags |= idle_flags(gun, bomb, pod);
        }
        let w = &mut self.walker;
        w.position.y = self.vertical.y;
        w.velocity.y = self.vertical.vy;
        Orders {
            gun: order,
            bomb: bomb_call,
            pod: pod_order,
            soul,
            ..Orders::default()
        }
    }

    /// En l'air pendant une reprise (`S + 0x24 > 0`, `0x020F5F3C`–`0x020F5F90`)
    /// `[CRA][CONFIRMÉ EXP-025]` (relevé 3 : `SP_12`, qui rebondit d'un pas sur l'autre, y
    /// passe un pas sur deux pendant ses reprises) : la reprise décompte ; état 26 (chef
    /// d'orchestre) ; gravité, puis vitesse verticale bornée à ± 2 rayons de bulle ; vitesse au
    /// sol nulle ; **ni** contrôle en l'air **ni** A. Puis le tronc commun : B est testé si la
    /// reprise vient de finir (`0x020F5F94`).
    fn airborne_recovery_step(
        &mut self,
        params: &MoverParams,
        flat_floor: bool,
        pad: Pad,
        gun: Option<(&Gun, &GunParams)>,
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
    ) -> Option<GunOrder> {
        let v = &mut self.vertical;
        v.landing_lag -= 1;
        v.vy -= params.jump.gravity;
        let cap = params.bubble_radius.raw().wrapping_mul(2);
        if v.vy.raw() > cap {
            v.vy = Fx32::from_raw(cap);
        } else if v.vy.raw() < -cap {
            v.vy = Fx32::from_raw(-cap);
        }
        v.y += v.vy;
        let w = &mut self.walker;
        w.speed = Fx32::ZERO;
        w.position.x += w.velocity.x;
        w.position.z += w.velocity.z;
        if flat_floor && v.y < params.jump.floor {
            v.land(&params.jump);
            w.flag = 1;
            self.airdashes = params.airdash.count;
        }
        let mut order = None;
        self.show_flags = SHOW_READY;
        if self.vertical.landing_lag <= 0
            && let Some((gun, gun_params)) = gun
        {
            order = self.try_shoot(pad, gun, gun_params);
        }
        if self.shooting.is_some() {
            self.show_flags = 0;
        } else if self.vertical.landing_lag <= 0 && trunk_idle(pad, bomb, pod) {
            self.show_flags |= idle_flags(gun, bomb, pod);
        }
        let w = &mut self.walker;
        w.position.y = self.vertical.y;
        w.velocity.y = self.vertical.vy;
        order
    }

    /// Un coup vient de faire sursauter le Robo ou de le projeter (`0x020F84EC`–`0x020F8610`,
    /// `0x020F8644`–`0x020F885C`, `0x020F8880`–`0x020F8B34`) : ce qu'il faisait s'arrête (tir,
    /// airdash, reprise), l'élan devient le recul, le drapeau passe à « en l'air »
    /// (`S + 1` = 2), et `IntegrateMotion` le fait avancer du recul seul, depuis sa position de
    /// début de pas (ce que la machine à états a avancé ce pas-là est annulé).
    fn launch(&mut self, reaction: Reaction, velocity: Vec3, before: Vec3) {
        self.reaction = Some(reaction);
        self.shooting = None;
        self.pausing = None;
        self.charging = None;
        self.cut = Cut {
            airdash: self.airdash,
            podding: self.podding.is_some(),
            bombing: self.bombing.is_some(),
        };
        self.bombing = None;
        self.airdash = None;
        self.podding = None;
        // `S + 0x24` et `S + 0x22` comptent désormais le sursaut : la reprise est coupée.
        // Une intensité d'atterrissage en attente (`S + 0x38`) est gardée. L'animation de ce
        // pas lit encore la reprise d'avant la coupure (`cut_recovery`).
        self.cut_recovery = self.vertical.recovering.then_some(self.vertical);
        let v = &mut self.vertical;
        v.recovering = false;
        v.landing_lag = 0;
        v.landing_total = 0;
        v.airborne = true;
        // Le coup accepté remet `S + 0x18` à 0 (`0x020F8394`) : ce décompte est aussi celui
        // des poussées du saut (posé par `0x020F59C8`) ; A tenu après le sursaut ne pousse plus
        // `[CRA][CONFIRMÉ EXP-062]`.
        v.pushes_left = 0;
        let w = &mut self.walker;
        w.velocity = velocity;
        w.flag = 2;
        w.position = before + velocity;
        v.y = w.position.y;
        v.vy = w.velocity.y;
    }

    /// Un pas de sursaut (`S + 4` = 9, `0x020F7C74`–`0x020F7D54`) : le décompte ; à 0, retour
    /// à l'état normal (`S + 0x24` = `S + 0x22` = 0) ; sinon vitesse au sol nulle et gravité ×
    /// `weight` (8.8, `+0x24` du dernier coup) sur l'élan. Puis `IntegrateMotion`, avec l'envie
    /// direction × vitesse au sol (nulle). Ni la croix ni A ne sont écoutés.
    ///
    /// L'atterrissage pendant le sursaut (suivi du sol) note son intensité ; la reprise qu'il
    /// donne n'est posée qu'au premier pas normal (relevé 1 : 3 pas après un sursaut en l'air).
    fn flinch_step(&mut self, mut timer: Timer, weight: u16, params: &MoverParams) {
        timer.left -= 1;
        if timer.left <= 0 {
            self.reaction = None;
        } else {
            self.reaction = Some(Reaction::Flinch(timer));
            self.fall(weight, params);
        }
        self.integrate_reaction(params);
    }

    /// Un pas de DOWN (`S + 4` = 10, `0x020F7D58`–`0x020F7FFC`).
    ///
    /// - Le décompte ; à 0, s'il reste des PV, le relevé commence (`S + 4` = 12, 15 pas, élan
    ///   nul, invulnérable `cmn001 + 0x000` pas) ; à 0 PV, le Robo reste couché.
    /// - Sinon : la projection s'arrête net contre un mur, une fois (`S + 8`) ; en l'air, le
    ///   repère `S + 0x22` suit le décompte ; au sol, l'atterrissage noté est oublié (pas de
    ///   reprise), les airdashes sont rendus et, couché depuis un moment, le Robo peut marteler
    ///   ([`Health::mash`]) ; vitesse au sol nulle, gravité × `weight` (`+0x2E` du dernier
    ///   coup).
    /// - Puis `IntegrateMotion` (envie nulle).
    fn down_step(
        &mut self,
        mut down: Down,
        weight: u16,
        held: Buttons,
        health: &mut Health,
        react: &ReactParams,
        params: &MoverParams,
    ) {
        // La variante 11 (coup de genre 6) a son propre pas : [`Mover::lava_down_step`].
        debug_assert!(!down.long, "DOWN de lave : lava_down_step");
        down.timer.left -= 1;
        if down.timer.left <= 0 {
            if health.hp > 0 {
                // `0x020F7FAC`–`0x020F7FE4`.
                self.reaction = Some(Reaction::GetUp(Timer {
                    left: GET_UP_STEPS,
                    total: GET_UP_STEPS,
                }));
                self.walker.velocity = Vec3::ZERO;
                // Rangé dans un octet signé (`strb`).
                health.guard = react.guard_time as i8;
            } else {
                self.reaction = Some(Reaction::Down(down));
            }
            self.integrate_reaction(params);
            return;
        }
        // Contre un mur (normale du glissement du pas précédent) : arrêt net, une fois.
        if self.wall.is_nonzero() && !down.stopped {
            down.stopped = true;
            self.walker.velocity = Vec3::ZERO;
        }
        if self.walker.flag == 2 {
            down.timer.total = down.timer.left;
        } else {
            // Couché depuis un moment (`0x020F7E6C`–`0x020F7F28`) : il peut marteler.
            let lain = down.timer.total - down.timer.left;
            let long_enough = if down.stopped { lain >= 15 } else { lain >= 14 };
            if long_enough && down.timer.left >= 15 {
                health.mash(held, &mut down.timer.left);
            }
            // `0x020F7F2C`–`0x020F7F78` : la chute notée ne donnera pas de reprise ; airdashes
            // rendus (`S + 0x3A28`, ou `S + 0x3A2A` pour un corps de type 1, EXP-025).
            self.vertical.landed = None;
            self.airdashes = params.airdash.count;
        }
        self.reaction = Some(Reaction::Down(down));
        self.fall(weight, params);
        self.integrate_reaction(params);
    }

    /// Un pas de DOWN de lave (`S + 4` = 11, `0x020F8004`–`0x020F8170`) `[CRA][CONFIRMÉ
    /// EXP-036]` (code lu ; relevé 16 : deux cycles dans la lave de `stage009`).
    ///
    /// Image : la lave a projeté le Robo vers le haut ; il retombe en se débattant, et le
    /// joueur peut encore le diriger.
    /// - Le décompte (`S + 0x24`, parti de `cmn001 + 0x3C` = 30) ; à 0 : s'il reste des PV, le
    ///   relevé (`S + 4` = 12) pour **30** pas (15 après un DOWN ordinaire), élan nul,
    ///   invulnérable (`cmn001 + 0x000`) ; à 0 PV, le Robo reste en sous-état 11 (décompte
    ///   remis à 1).
    /// - Sinon, en l'air : contrôle en l'air (croix `wish`), puis la gravité entière ; au sol :
    ///   rien. Vitesse au sol nulle.
    /// - Puis `IntegrateMotion` (envie nulle).
    fn lava_down_step(
        &mut self,
        mut down: Down,
        wish: Vec3,
        health: &mut Health,
        react: &ReactParams,
        params: &MoverParams,
    ) {
        // Le son du premier pas (`0x020F801C`).
        if down.timer.left == down.timer.total {
            self.sounds.push(RoboSound::HitRoboMag);
        }
        down.timer.left -= 1;
        if down.timer.left <= 0 {
            if health.hp > 0 {
                // `0x020F8144`–`0x020F8170`.
                self.reaction = Some(Reaction::GetUp(Timer {
                    left: LAVA_GET_UP_STEPS,
                    total: LAVA_GET_UP_STEPS,
                }));
                self.walker.velocity = Vec3::ZERO;
                health.guard = react.guard_time as i8;
            } else {
                // `0x020F8128`–`0x020F8140` : il reste là, décompte à 1.
                down.timer.left = 1;
                self.reaction = Some(Reaction::Down(down));
            }
        } else {
            if self.walker.flag == 2 {
                // `0x020F8050`–`0x020F80D4` : `VEC_MultAdd`, y à 0, plafond, puis la gravité.
                air_control(&mut self.walker.velocity, wish, &params.air);
                self.walker.velocity.y -= params.jump.gravity;
            }
            self.walker.speed = Fx32::ZERO;
            self.reaction = Some(Reaction::Down(down));
        }
        self.integrate_reaction(params);
    }

    /// Un pas de relevé (`S + 4` = 12, `0x020F81B4`–`0x020F8238`) : le décompte ; à 0, retour
    /// à l'état normal (le repère `S + 0x22` garde sa valeur, 15). À **chaque** pas, y compris
    /// le dernier, l'invulnérabilité est remise au plein (`cmn001 + 0x000`) : elle ne décompte
    /// qu'une fois le Robo debout. Ni gravité ni élan (nul depuis la fin du DOWN) ; puis
    /// `IntegrateMotion` (envie nulle).
    fn get_up_step(
        &mut self,
        mut timer: Timer,
        health: &mut Health,
        react: &ReactParams,
        params: &MoverParams,
    ) {
        timer.left -= 1;
        if timer.left > 0 {
            self.reaction = Some(Reaction::GetUp(timer));
            // La marque REBIRTH à chaque pas du relevé ; à son dernier pas, le combo prend fin
            // (`0x020F8210`, `0x020F8228`) `[CRA][code lu]`.
            health.combo.mark(crate::combo::MARK_REBIRTH);
        } else {
            health.combo.end();
            self.reaction = None;
            let v = &mut self.vertical;
            v.landing_lag = 0;
            v.landing_total = timer.total;
            v.recovering = false;
        }
        health.guard = react.guard_time as i8;
        self.integrate_reaction(params);
    }

    /// Vitesse au sol nulle et gravité × `weight` (8.8) sur l'élan, pendant une réaction.
    fn fall(&mut self, weight: u16, params: &MoverParams) {
        let w = &mut self.walker;
        w.speed = Fx32::ZERO;
        let pull = params
            .jump
            .base_gravity
            .raw()
            .wrapping_mul(i32::from(weight))
            >> 8;
        w.velocity.y -= Fx32::from_raw(pull);
    }

    /// `IntegrateMotion` pendant une réaction : envie = direction × vitesse au sol.
    fn integrate_reaction(&mut self, params: &MoverParams) {
        let w = &mut self.walker;
        w.ground_step(Vec3::ZERO, true, &params.walk);
        self.vertical.y = w.position.y;
        self.vertical.vy = w.velocity.y;
    }

    /// Départ de la visée de la bombe, au sol (`0x020F61C4`–`0x020F62C8`) `[CRA]` code lu : la
    /// bombe est prête (`0x020EA8AC` : ni délai ni recharge), R tout juste appuyé, et assez de
    /// cases libres pour les obus de la salve qui restent à lancer. Le Robo passe au sous-état
    /// 2 (délai `cmn001 + 0x02`) et la visée commence (`0x020EA8DC`, mode 0 au sol, 1 en
    /// l'air : bloc « air » de la fiche).
    fn try_bomb(&mut self, pad: Pad, bomb: &Bomb, bomb_params: &BombParams) -> Option<BombCall> {
        if !bomb.is_ready() || !pad.pressed.contains(Buttons::R) {
            return None;
        }
        let air = self.walker.flag == 2;
        let block = bomb_params.block(air);
        let free = bomb
            .shells
            .iter()
            .filter(|s| s.state == ShellState::Free)
            .count() as i32;
        if free < block.shells_per_volley - i32::from(bomb.fired) {
            return None;
        }
        self.bombing = Some(Bombing {
            countdown: bomb_params.aim_delay,
            total: bomb_params.aim_delay,
        });
        Some(BombCall::Aim { air })
    }

    /// La charge du pod, au début du tronc commun des commandes (`0x020F5FA0`–`0x020F6100`)
    /// `[CRA][CONFIRMÉ EXP-030]` (film `pickup_pod_charge`) : pod à charge (`0x0F4` ≠ 0) et
    /// place libre (pods en vol < `0x0A0`) ; L tenu : la charge monte (et le reste du tronc
    /// est sauté) ; L lâché avec une charge : le geste commence, la croix `cross` gardée.
    fn try_charge(
        &mut self,
        pad: Pad,
        pod: Option<(&Pod, &PodParams)>,
        cross: Vec3,
        params: &MoverParams,
    ) -> Option<PodOrder> {
        let (pod, pod_params) = pod?;
        let room = u16::from(pod.in_flight) < pod_params.max_in_flight;
        if !pod_params.charge || !room {
            return None;
        }
        if pad.held.contains(Buttons::L) {
            return Some(PodOrder::Charge {
                restart: pad.pressed.contains(Buttons::L),
            });
        }
        if pod.charge == 0 {
            return None;
        }
        self.start_podding(params, pod_params.class);
        Some(PodOrder::Ready {
            cross,
            reset_charge: false,
        })
    }

    /// L sans charge (`0x020F62CC`–`0x020F6388`, après la bombe) `[CRA][CONFIRMÉ EXP-030]`
    /// (film `pickup_pod`) : L tout juste appuyé, place libre (sinon le Robo **refuse**, le pod
    /// n'est même pas appelé), pod sans charge : le geste commence, la croix `cross` gardée,
    /// la charge remise à 0.
    fn try_pod(
        &mut self,
        pad: Pad,
        pod: Option<(&Pod, &PodParams)>,
        cross: Vec3,
        params: &MoverParams,
    ) -> Option<PodOrder> {
        let (pod, pod_params) = pod?;
        if !pad.pressed.contains(Buttons::L)
            || u16::from(pod.in_flight) >= pod_params.max_in_flight
            || pod_params.charge
        {
            return None;
        }
        self.start_podding(params, pod_params.class);
        Some(PodOrder::Ready {
            cross,
            reset_charge: true,
        })
    }

    /// L'entrée dans le geste (`S + 4` = 4) : le minuteur dans `S + 0x24` et `S + 0x22`. Ni la
    /// vitesse ni l'élan ne changent (le pas en cours continue : marche, ou chute).
    ///
    /// Un pod de type 2 (`fiche + 0xFF`, `PO_HADRON`) prend la durée `cmn001 + 0x34` (15) au
    /// lieu de `cmn001 + 0x04`, et arrête le Robo : élan et vitesse au sol à 0
    /// (`0x020F6308`–`0x020F6348`, `0x020F60A0`–`0x020F60E0`) `[CRA][CONFIRMÉ EXP-037]`
    /// (`pod041`). Au sol, l'arrêt vient après le calcul de vitesse du pas
    /// ([`Halt::Bomb`], comme la visée) ; en l'air, tout de suite.
    fn start_podding(&mut self, params: &MoverParams, class: u8) {
        let hadron = class == 2;
        let total = if hadron {
            params.hadron_pod_gesture
        } else {
            params.pod_gesture
        };
        // Au sol, l'arrêt vient après le calcul de vitesse du pas ([`Halt::Bomb`]) : l'animation
        // de ce pas lit encore la vitesse d'avant `[CRA][CONFIRMÉ EXP-074 : hadron18, cmd099,
        // la course gardée au pas du geste, image 12 416]`.
        if hadron && self.walker.flag == 2 {
            self.walker.velocity = Vec3::ZERO;
            self.walker.speed = Fx32::ZERO;
            self.vertical.vy = Fx32::ZERO;
        }
        self.podding = Some(Podding {
            countdown: total,
            total,
            hadron,
        });
        self.vertical.landing_total = total;
    }

    /// Un pas de l'attaque chargée (`S + 4` = 8, `0x020F77CC`–`0x020F7C70`) `[CRA]` code lu
    /// (EXP-031) : [`Charge::step`] décide de la vitesse ; le drapeau passe à 2 quand elle est
    /// posée ou qu'une phase commence ; puis `IntegrateMotion` (envie nulle : la vitesse au sol
    /// est à 0 depuis l'entrée). À la fin : retour au sous-état 0, vitesse au sol à 0, et
    /// l'atterrissage en attente oublié (`S + 0x38` = 0) : pas de reprise après l'attaque.
    ///
    /// Rend les effets du pas (EXP-046) : la touche, et la trace de la ruée aux pieds du Robo
    /// (sa place juste avant `Charge::step`, `S + 0x70`).
    fn charging_step(
        &mut self,
        mut charge: Charge,
        target: Vec3,
        input: &mut ChargeInput<'_>,
        params: &MoverParams,
    ) -> Orders {
        // Vers l'adversaire, à plat (`sp + 0x178`, au début d'`UpdateRobo`) ; un vecteur nul
        // décale le Robo d'un trait en x (`0x020F5144`).
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let mut toward = flat(target - self.walker.position);
        if !toward.is_nonzero() {
            self.walker.position.x += Fx32::from_raw(1);
            toward = flat(target - self.walker.position);
        }
        let view = ChargeView {
            toward_foe: toward.normalize_or_up(),
            center: input.center,
            foe_sphere: input.foe_sphere,
            sees_foe: input.sees_foe,
            foe_guarded: input.foe_guarded,
        };
        // La fiche rangée à l'entrée dans `[objet + 0x730]` : celle du corps, ou, pour l'attaque
        // en l'air, `cmn001 + 0x84` (EXP-037).
        let sheet = match (charge.air, input.air_params) {
            (true, Some(air)) => air,
            _ => input.params,
        };
        let out = charge.step(&view, sheet, input.foe_mail);
        let orders = Orders {
            charge_hit: out.struck,
            charge_trail: out.trail.then_some(self.walker.position),
            ..Orders::default()
        };
        let w = &mut self.walker;
        if let Some(v) = out.velocity {
            w.velocity = v;
        }
        if out.lift_off {
            w.flag = 2;
        }
        if out.finished {
            self.charging = None;
            w.speed = Fx32::ZERO;
            self.vertical.landed = None;
        } else {
            self.charging = Some(charge);
        }
        integrate(
            &mut w.position,
            &mut w.velocity,
            &mut w.flag,
            Vec3::ZERO,
            w.ground,
            params.walk.motion,
        );
        self.vertical.y = w.position.y;
        self.vertical.vy = w.velocity.y;
        orders
    }

    /// Un pas du geste du pod (`S + 4` = 4, `0x020F6A44`–`0x020F6C24`) `[CRA][CONFIRMÉ
    /// EXP-030]` (films `pickup_pod`, `pickup_pod_air`, `pickup_pod_charge`) :
    /// - minuteur ≤ 0 : retour au sous-état 0 (le pas avance quand même, sans gravité) ;
    /// - sinon, en l'air : descente constante (`cmn001 + 0x48`) ; au premier pas (minuteur =
    ///   total) : le lancer, dans la direction de la croix gardée (normalisée) si elle n'est pas
    ///   nulle, sinon vers l'adversaire à plat (`sp + 0x178`, début du pas) ; minuteur − 1.
    ///
    /// Ni virage ni accélération : au sol, le Robo **glisse** à sa vitesse (film `pickup_pod`,
    /// L en marchant : 1,176 tout le geste) ; en l'air, il avance de son élan.
    fn podding_step(
        &mut self,
        mut podding: Podding,
        pod: Option<(&Pod, &PodParams)>,
        target: Vec3,
        params: &MoverParams,
    ) -> Orders {
        let airborne = self.walker.flag == 2;
        let mut orders = Orders::default();
        if podding.countdown <= 0 {
            self.podding = None;
            self.vertical.landing_lag = 0;
        } else {
            if airborne {
                self.vertical.vy = -params.shot_descent;
            }
            if podding.countdown == podding.total
                && let Some((pod, _)) = pod
            {
                let direction = if pod.aim.is_nonzero() {
                    pod.aim.normalize()
                } else {
                    let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
                    let mut to_target = flat(target - self.walker.position);
                    if !to_target.is_nonzero() {
                        // Le jeu décale alors sa propre position d'un trait (`0x020F514C`).
                        self.walker.position.x += Fx32::from_raw(1);
                        to_target = flat(target - self.walker.position);
                    }
                    to_target.normalize_or_up()
                };
                orders.pod = Some(PodOrder::Launch {
                    direction,
                    air: airborne,
                });
            }
            podding.countdown -= 1;
            self.podding = Some(podding);
        }
        let w = &mut self.walker;
        if airborne {
            // `IntegrateMotion`, drapeau 2 : l'élan (horizontal gardé, vertical = la descente).
            w.velocity.y = self.vertical.vy;
            w.position += w.velocity;
            self.vertical.y = w.position.y;
        } else {
            w.ground_step(Vec3::ZERO, true, &params.walk);
            w.position.y = self.vertical.y;
            w.velocity.y = self.vertical.vy;
        }
        orders
    }

    /// Un pas de pause (`S + 4` = 3, `0x020F69AC`–`0x020F6A40`) `[CRA][CONFIRMÉ EXP-037]` : le
    /// décompte ; à 0, retour au sous-état 0. Aucune commande n'est lue. Au sol, le Robo ne
    /// bouge pas (vitesse et élan nuls depuis la visée) ; en l'air, il avance de son élan,
    /// descente comprise (gardée, sans gravité), et le suivi du sol décide de l'atterrissage.
    fn pausing_step(&mut self, mut pausing: Pausing, params: &MoverParams) {
        pausing.countdown -= 1;
        self.pausing = (pausing.countdown > 0).then_some(pausing);
        let w = &mut self.walker;
        if w.flag == 2 {
            w.velocity.y = self.vertical.vy;
            w.position += w.velocity;
            self.vertical.y = w.position.y;
        } else {
            w.ground_step(Vec3::ZERO, true, &params.walk);
            w.position.y = self.vertical.y;
            w.velocity.y = self.vertical.vy;
        }
    }

    /// Un pas de visée de la bombe (`S + 4` = 2, `0x020F66C0`–`0x020F69A8`) `[CRA]` code lu ;
    /// `[CONFIRMÉ EXP-028]` (films `pickup_bombe`, `pickup_bombe_air`) : le délai décompte ;
    /// ensuite, le Robo demande le lancer dès que R n'est plus tenu (puis à chaque pas, lancer
    /// commencé), avec le bloc de l'endroit où il est **à ce pas** (posé en pleine visée : le
    /// bloc au sol). (La croix recopiée dans la poussée du curseur, `0x020F66CC`, l'est déjà :
    /// c'est le même vecteur.) Au sol, le Robo ne bouge pas (vitesse et élan nuls depuis
    /// l'entrée) ; en l'air, il descend à vitesse constante (`cmn001 + 0x48`, comme le tir en
    /// l'air, `0x020F697C`). Son regard et son animation sont l'affaire du chef d'orchestre.
    fn bombing_step(
        &mut self,
        mut bombing: Bombing,
        pad: Pad,
        bomb: &Bomb,
        params: &MoverParams,
    ) -> Orders {
        let airborne = self.walker.flag == 2;
        let mut orders = Orders::default();
        if bombing.countdown > 0 {
            bombing.countdown -= 1;
        } else if !pad.held.contains(Buttons::R) || bomb.throwing != 0 {
            orders.bomb = Some(BombCall::Throw { air: airborne });
        }
        self.bombing = Some(bombing);
        let w = &mut self.walker;
        if airborne {
            // `IntegrateMotion`, drapeau 2 : l'élan (horizontal nul depuis l'entrée) et la
            // descente ; le suivi du sol décidera de l'atterrissage.
            self.vertical.vy = -params.shot_descent;
            w.velocity.y = self.vertical.vy;
            w.position += w.velocity;
            self.vertical.y = w.position.y;
        } else {
            w.ground_step(Vec3::ZERO, true, &params.walk);
            w.position.y = self.vertical.y;
            w.velocity.y = self.vertical.vy;
        }
        orders
    }

    /// Départ d'un tir (`0x020F6100`–`0x020F619C`) : B tout juste appuyé, Select non appuyé
    /// dans le même pas (bit `0x4`), pistolet libre. `[CRA]` code lu ; au sol
    /// `[CONFIRMÉ EXP-019]` par le film du relevé 5. Jamais appelé pendant la reprise à
    /// l'atterrissage (B y est ignoré, film `pickup_reprise`), sauf au pas où elle s'achève
    /// (EXP-025).
    fn try_shoot(&mut self, pad: Pad, gun: &Gun, gun_params: &GunParams) -> Option<GunOrder> {
        if !pad.pressed.contains(Buttons::B)
            || pad.pressed.contains(Buttons::SELECT)
            || gun.is_busy()
        {
            return None;
        }
        let airborne = self.walker.flag == 2;
        let kind = if airborne {
            ShotKind::Air
        } else {
            ShotKind::Ground
        };
        let countdown = i16::from(gun_params.block(kind).startup);
        self.walker.velocity = Vec3::ZERO;
        self.shooting = Some(Shooting {
            countdown,
            airborne,
        });
        // Le délai est aussi recopié dans `S + 0x22` (`0x020F6170`–`0x020F6174`), comme au
        // départ du pod `[CRA][code lu ; CONFIRMÉ EXP-046]` (scène `surcharge` : l'adversaire
        // qui tire, `S₂ + 0x22` = 3).
        self.vertical.landing_total = countdown;
        // Délai nul : le pistolet part dans ce même pas.
        (countdown <= 0).then_some(GunOrder::Start(kind))
    }

    /// Un pas dans la « bulle de tir » (`0x020F6560`–`0x020F66BC`).
    ///
    /// En l'air (drapeau 2), le Robo reste figé jusqu'au départ du pistolet, puis descend à
    /// vitesse constante ; l'atterrissage (`Vertical::landed`) attend la fin du tir pour
    /// devenir une reprise. Au sol, il glisse, puis s'arrête net pendant la vulnérabilité.
    fn shooting_step(
        &mut self,
        mut shooting: Shooting,
        gun: &Gun,
        gun_params: &GunParams,
        params: &MoverParams,
    ) -> Option<GunOrder> {
        let airborne = self.walker.flag == 2;
        if gun.is_busy() {
            if airborne {
                // En l'air : descente constante (états 20 et 21).
                self.vertical.vy = -params.shot_descent;
            } else if gun.in_recovery(gun_params) {
                // Au sol, pendant la vulnérabilité : arrêt net (état 19).
                self.walker.speed = Fx32::ZERO;
            }
        } else if shooting.countdown <= 0 {
            // Le pistolet a fini : le Robo retrouve ses commandes au pas suivant.
            self.shooting = None;
        }
        let kind = if shooting.airborne {
            ShotKind::Air
        } else {
            ShotKind::Ground
        };
        let order = (shooting.countdown == 1).then_some(GunOrder::Start(kind));
        if shooting.countdown > 0 {
            shooting.countdown -= 1;
        }
        if self.shooting.is_some() {
            self.shooting = Some(shooting);
        }
        let w = &mut self.walker;
        if airborne {
            // `IntegrateMotion`, drapeau 2 : avancer de l'élan (horizontal nul depuis le
            // départ, vertical = la descente ou 0). Le suivi du sol décidera de l'atterrissage.
            w.velocity.y = self.vertical.vy;
            w.position += w.velocity;
            self.vertical.y = w.position.y;
        } else {
            // Virage et vitesse sautés (comme pendant la reprise) : la croix est ignorée, la
            // vitesse au sol est gardée, `IntegrateMotion` fait glisser le Robo.
            w.ground_step(Vec3::ZERO, true, &params.walk);
            w.position.y = self.vertical.y;
            w.velocity.y = self.vertical.vy;
        }
        order
    }

    /// Après le déplacement du pas : le glissement contre le décor, puis le suivi du sol,
    /// qui décide de l'atterrissage (ou de la chute, si le Robo quitte un bord).
    fn collide(&mut self, terrain: &Terrain, before: Vec3, params: &MoverParams) {
        let w = &mut self.walker;
        let slid = slide(
            &terrain.world,
            before,
            w.position,
            &mut w.velocity,
            w.flag == 2,
            terrain.bubble,
        );
        self.wall = slid.wall;
        self.surface.wall_hit = slid.wall_hit;
        let w = &mut self.walker;
        let mut footing = Footing {
            position: slid.position,
            velocity: w.velocity,
            airborne: w.flag == 2,
            ground: w.ground,
            push: Vec3::ZERO,
            touched: None,
        };
        let ground = GroundParams {
            step_down: terrain.bubble.lift - terrain.bubble.radius,
            gravity: params.jump.gravity,
            reference_fall: params.jump.reference_fall,
        };
        let airdashing = self.airdash.is_some();
        let outcome = follow_ground(
            &terrain.world,
            &mut footing,
            slid.probe_top,
            airdashing,
            &ground,
        );
        w.position = footing.position;
        w.velocity = footing.velocity;
        w.ground = footing.ground;
        match outcome {
            Outcome::Landed { intensity } => {
                self.vertical.touch_down(footing.position.y, intensity);
                w.flag = 1;
                self.airdashes = params.airdash.count;
            }
            Outcome::NoGround | Outcome::TooLow => {
                // Quitter un bord en marchant : le Robo tombe, sans poussée de saut.
                if !self.vertical.airborne {
                    self.vertical.airborne = true;
                    self.vertical.pushes_left = 0;
                }
                w.flag = 2;
            }
            Outcome::Standing | Outcome::Blocked => {}
        }
        self.vertical.y = w.position.y;
        self.vertical.vy = w.velocity.y;
        // Ce que le suivi du sol tire du bloc résultat (`0x020F94C8`–`0x020F968C`) : seulement
        // dans la branche où le Robo est **posé** (debout ou atterri : le fil à plomb a touché
        // assez haut, ni airdash, ni montée en l'air) `[CRA][CONFIRMÉ EXP-038]` (code lu ;
        // film `leg_leg001_stage015`, `arena_frames.rs`). Le fil à plomb vient d'y écrire :
        // le bloc porte alors les drapeaux de l'objet qu'il a touché (bloc à pousser, glace,
        // `dmg`, poussée du sol). Ailleurs, rien n'est lu : le sol « trop bas » (en l'air, ou
        // un bord quitté) remet seulement la poussée à zéro (`0x020F96AC`) ; rien sous le
        // Robo, ou montée et airdash, ne touchent à rien. Image : un Robo qui saute au-dessus
        // de la lave voit la lave au bout de son fil à plomb, mais ne s'y brûle pas tant qu'il
        // ne s'y pose pas.
        let posed = matches!(outcome, Outcome::Standing | Outcome::Landed { .. });
        self.surface.block_dmg = posed
            && footing
                .touched
                .is_some_and(|o| terrain.world.objects[o].is_dmg());
        self.surface.wall_dmg = slid
            .stopped_by
            .is_some_and(|object| terrain.world.objects[object].is_dmg());
        self.surface.lift = None;
        if outcome == Outcome::TooLow {
            self.surface.push = Vec3::ZERO;
        }
        if let Some(index) = footing.touched.filter(|_| posed) {
            self.surface.object = Some(index);
            let object = &terrain.world.objects[index];
            if object.is_push() {
                self.surface.lift = self.surface.object;
            }
            self.surface.ice = object.is_ice();
            // `0x02026790` : le déplacement de l'objet pendant ce tour, plus, sur un tapis,
            // sa direction × la vitesse des tapis (produits arrondis). `[combat + 8]`
            // ouvert supposé `[HYPOTHÈSE, hors d'atteinte : avant le combat rien ne bouge, l'ouverture ne change aucun relevé]` : avant le combat, rien ne bouge et
            // `belt_speed` vaut 0 (voir `Training`).
            let belt = object.belt.map_or(Vec3::ZERO, |direction| {
                Vec3::from_raw(direction.raw().map(|c| {
                    ((i64::from(c) * i64::from(params.belt_speed.raw()) + 0x800) >> 12) as i32
                }))
            });
            self.surface.push = object.carry(footing.position) + belt;
        }
    }

    /// La direction d'un coup de lave : le vecteur `sp + 0x148` d'`UpdateRobo` à la fin de la
    /// machine à états, aplati (y = 0) puis ramené à la longueur 1 (`VEC_Normalize`), ou, s'il
    /// est nul, `None` : le regard **de fin de pas** (`sp + 0x13C`, celui qui est ensuite écrit
    /// en `S + 0xF4`, cran de pivot compris), que seul le chef d'orchestre connaît
    /// (`0x020F9740`–`0x020F976C`, rangé en `0x020F9898`) `[CRA][code lu ; EXP-049 ; EXP-052 :
    /// Robo qui pivote à l'arrêt, élan nul]`. Le vecteur part de l'élan d'entrée ; selon le
    /// sous-état (« le regard » : `look`, le regard d'entrée) :
    /// - libre, en l'air : vers l'adversaire s'il le voit, sinon le regard ;
    /// - libre, au sol, à l'arrêt (vitesse `S + 0x68` < 1 après son pas) : **l'élan** s'il le
    ///   voit, sinon le regard ;
    /// - libre, au sol, en marche : vers l'adversaire s'il le voit, sinon la direction de
    ///   marche (`S + 0x94`) ;
    /// - tir (`S + 4` = 1) : vers l'adversaire ;
    /// - bombe (2) : au sol, l'élan ; en l'air, la direction de la visée (`iStack_184`, pas
    ///   encore reproduite : le regard `[INCONNU]`) ;
    /// - pause après une salve (3) : l'élan ;
    /// - pod (4), airdash (6, la lave n'y est pas lue) : le regard `[INCONNU]` pour le pod ;
    /// - attaque chargée (8), réactions (9, 10, 12) : le regard.
    ///
    /// Image : la lave pousse le Robo « dans le sens où il allait » ; le jeu prend ce sens dans
    /// une variable que chaque geste remplit à sa façon (`stage015` : l'adversaire, à l'arrêt
    /// sur un tapis, emporté par lui, reçoit (0 ; 0 ; 1), la direction du tapis, et se tourne).
    fn lava_direction(&self, entry: &Entry, look: Vec3, sees: bool) -> Option<Vec3> {
        let heading = match entry.state {
            EntryState::Free if entry.airborne => {
                if sees {
                    entry.to_enemy
                } else {
                    look
                }
            }
            EntryState::Free if self.walker.speed.raw() < 1 => {
                if sees {
                    entry.velocity
                } else {
                    look
                }
            }
            EntryState::Free => {
                if sees {
                    entry.to_enemy
                } else {
                    self.walker.direction
                }
            }
            EntryState::Shooting => entry.to_enemy,
            EntryState::Bombing if !entry.airborne => entry.velocity,
            EntryState::Pausing => entry.velocity,
            EntryState::Bombing
            | EntryState::Podding
            | EntryState::Airdash
            | EntryState::Charging
            | EntryState::Reacting => look,
        };
        let flat = Vec3::new(heading.x, Fx32::ZERO, heading.z);
        flat.is_nonzero().then(|| flat.normalize())
    }

    /// Départ de l'airdash (`0x020F5DC0`–`0x020F5EC0`) : A tout juste appuyé en l'air, avec des
    /// airdashes restants. L'élan est remis à zéro ; le reste du pas est un pas en l'air normal
    /// (contrôle en l'air, gravité).
    fn start_airdash(&mut self, wish: Vec3, target: Vec3, params: &MoverParams) {
        self.airdashes -= 1;
        self.soiling.legs += i32::from(params.soil.airdash);
        let kind = AirdashKind::of(params.airdash.body_type);
        self.airdash = Some(Airdash {
            prep_left: params.airdash.prep_steps,
            // Le double saut ne pose pas l'élan `S + 0x18` (`0x020F5DF8`).
            dash_left: match kind {
                AirdashKind::Dash | AirdashKind::Transform => params.airdash.dash_steps,
                AirdashKind::DoubleJump => 0,
            },
            kind,
        });
        self.walker.velocity = Vec3::ZERO;
        self.vertical.vy = Fx32::ZERO;
        self.vertical.pushes_left = 0;
        // Orientation : la direction voulue ; sans croix, la direction de l'adversaire vue de
        // dessus (calculée au début d'`UpdateRobo`, `0x020F511C`–`0x020F5168`) s'il est en
        // vue, sinon le regard actuel ([`Mover::blind_look`]).
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let chosen = if wish.is_nonzero() {
            wish
        } else if let Some(look) = self.blind_look {
            look
        } else {
            let mut to_target = flat(target - self.walker.position);
            if !to_target.is_nonzero() {
                // Le jeu décale alors sa propre position d'un trait (division par zéro évitée).
                self.walker.position.x += Fx32::from_raw(1);
                to_target = flat(target - self.walker.position);
            }
            to_target.normalize_or_up()
        };
        self.orientation = flat(chosen).normalize_or_up();
    }

    /// L'élan de l'airdash : orientation × vitesse, tourné de `angle` autour de l'axe
    /// horizontal `(0, 1, 0) × orientation` (`0x02033804`, `0x0206A41C`, `0x02033EC4`).
    fn tilted_dash(&self, angle: Angle, params: &MoverParams) -> Vec3 {
        let dash = self.orientation.scale(params.airdash.dash_speed);
        let axis = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO).cross(self.orientation);
        dash.rotate_axis(axis, angle).unwrap_or(dash)
    }

    /// Un pas de transformation (`S + 4` = 7, `0x020F6EC4`–`0x020F77C8`) `[CRA]` (code lu,
    /// EXP-025), sans arme utilisée. Ni gravité ni contrôle en l'air (`[sp + 0x2C]` = 1).
    ///
    /// 1. `S + 0x24 > 0` (préparation, puis retour) : élan = [`Mover::tilted_dash`], incliné de
    ///    `−[body + 0x1C0]` tant qu'un élan reste à faire, de `+[body + 0x1C0]` au retour
    ///    (`ldrh`, sans `rsb`) ; puis `S + 0x24` −1.
    /// 2. Sinon, élan restant (`S + 0x18 ≠ 0`) : décompte ; `S + 0x26` −1 s'il n'est pas nul ;
    ///    la croix tourne l'orientation d'au plus `S + 0x3A06` (`VEC_RotateY`) ; au dernier
    ///    pas, le retour dure `S + 0x24 = S + 0x3A1A` pas ; élan incliné de `−angle`.
    /// 3. Sinon, fin : retour au sous-état 0 (2 si `[S + 0x2E3C]` = 1, jamais vu
    ///    `[INCONNU]`), `S + 0x26 = S + 0x3A1A`, vitesse au sol nulle, élan inchangé.
    #[allow(clippy::too_many_arguments)]
    fn transform_step(
        &mut self,
        mut airdash: Airdash,
        wish: Vec3,
        target: Vec3,
        params: &MoverParams,
        pad: Pad,
        gun: Option<(&Gun, &GunParams)>,
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
    ) -> Orders {
        let tilt = params.airdash.tilt;
        let (mut order, mut pod_order, mut bomb_call) = (None, None, None);
        let mut soul = false;
        if airdash.prep_left > 0 {
            let angle = if airdash.dash_left != 0 {
                tilt
            } else {
                Angle::from_raw(tilt.raw().wrapping_neg())
            };
            self.walker.velocity = self.tilted_dash(angle, params);
            airdash.prep_left -= 1;
            self.airdash = Some(airdash);
        } else if airdash.dash_left != 0 {
            // Le son du premier pas de l'élan (`0x020F704C`).
            if airdash.dash_left == params.airdash.dash_steps {
                self.sounds.push(RoboSound::Body2Again);
            }
            airdash.dash_left -= 1;
            // Les armes pendant l'élan du vol (`0x020F7080`–`0x020F715C`) `[CRA][CONFIRMÉ
            // EXP-037]` (code lu ; films `body_SP_14` à `SP_16` : ligne `T` appelée depuis
            // `0x020F7120`) : `S + 0x26` ≤ 0, B appuyé, pod sans charge, bombe ni chargée ni en
            // visée (`+0x14` = 0, `+0x10` ≠ 1), pistolet libre : tir en l'air tout de suite
            // (genre 2), sans changer de sous-état ; puis `S + 0x26` = (`recovery` + `volleys` ×
            // `interval`) × `stun_time` >> 8, bloc « air ».
            // Sinon, dans l'ordre du même gestionnaire (`0x020F70D8`–`0x020F7400`) `[CRA][code
            // lu ; CONFIRMÉ EXP-062]` (adversaire `cmd025`, `LT_02`) : L tenu avec un pod qui se
            // charge (la charge monte, repart de 0 si L vient d'être appuyé) ; une charge à
            // relâcher : le pod part **tout de suite**, sans geste, et `S + 0x26` = la durée du
            // geste ; L appuyé : le pod part tout de suite ; tous trois vident `S + 0x2C`. Le
            // lancer va vers la croix (normalisée), sinon vers l'adversaire à plat. Puis R (la
            // bombe), le toucher ; quand rien ne part, les armes libres sont notées comme au
            // bout du tronc, sans le bit `0x20` (`S + 0x2C` = `0x1C` pendant le vol de `LT_02`).
            // R (ou une visée en cours) : les armes libres notées, puis, assez d'obus libres pour
            // la salve (bloc « air », `fiche + 0x134`), la visée en l'air tant que R est tenu
            // (mode 1), sinon le lancer en l'air (mode 3), redemandés à chaque pas ; le vol
            // continue, et `S + 0x2C` est vidé.
            // Enfin le toucher, en dernier : la Fusion pure (`SoulActivate`, `FusionActivateDAt`)
            // `[CRA][code lu]`.
            let (pod_charge, room, chargeable) = pod.map_or((0, false, false), |(p, pp)| {
                (
                    p.charge,
                    u16::from(p.in_flight) < pp.max_in_flight,
                    pp.charge,
                )
            });
            let (bomb_charge, aiming, bomb_ready) = bomb.map_or((0, false, false), |(b, _)| {
                (b.charge, b.aiming == 1, b.is_ready())
            });
            let b_path =
                pad.pressed.contains(Buttons::B) && pod_charge == 0 && bomb_charge == 0 && !aiming;
            let holding =
                !aiming && room && chargeable && bomb_charge == 0 && pad.held.contains(Buttons::L);
            let releasing = !aiming && room && chargeable && pod_charge != 0;
            let pressing = !aiming && room && bomb_charge == 0 && pad.pressed.contains(Buttons::L);
            let r_path = aiming
                || (bomb_ready
                    && pod_charge == 0
                    && (pad.held | pad.released).contains(Buttons::R));
            let launch = || {
                let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
                let direction = if wish.is_nonzero() {
                    wish.normalize()
                } else {
                    flat(target - self.walker.position).normalize_or_up()
                };
                PodOrder::Launch {
                    direction,
                    air: self.walker.flag == 2,
                }
            };
            if self.vertical.lag_bonus <= 0 {
                if b_path {
                    if let Some((g, gp)) = gun
                        && !g.is_busy()
                    {
                        order = Some(GunOrder::Start(ShotKind::Air));
                        let block = gp.block(ShotKind::Air);
                        let base = i32::from(block.recovery)
                            + i32::from(block.volleys) * i32::from(block.interval);
                        self.vertical.lag_bonus =
                            (base.wrapping_mul(i32::from(gp.stun_time)) >> 8) as i16;
                    }
                } else if holding {
                    pod_order = Some(PodOrder::Charge {
                        restart: pad.pressed.contains(Buttons::L),
                    });
                } else if releasing {
                    pod_order = Some(launch());
                    self.vertical.lag_bonus = params.pod_gesture;
                } else if pressing {
                    pod_order = Some(launch());
                } else if r_path {
                    self.show_flags |= idle_flags(gun, bomb, pod) & !SHOW_IDLE;
                    if let Some((b, bp)) = bomb {
                        let free = b
                            .shells
                            .iter()
                            .filter(|s| s.state == ShellState::Free)
                            .count();
                        if bp.block(true).shells_per_volley - i32::from(b.fired) <= free as i32 {
                            bomb_call = Some(if pad.held.contains(Buttons::R) {
                                BombCall::Aim { air: true }
                            } else {
                                BombCall::Throw { air: true }
                            });
                            self.show_flags = 0;
                        }
                    }
                } else if pad.touched {
                    soul = true;
                } else {
                    self.show_flags |= idle_flags(gun, bomb, pod) & !SHOW_IDLE;
                }
            }
            let bonus = &mut self.vertical.lag_bonus;
            if *bonus != 0 {
                *bonus -= 1;
            }
            if wish.is_nonzero() {
                self.steer(wish, params.airdash.transform_turn);
            }
            if airdash.dash_left == 0 {
                airdash.prep_left = params.airdash.lag_bonus;
            }
            self.walker.velocity = self.tilted_dash(tilt, params);
            self.airdash = Some(airdash);
        } else {
            self.airdash = None;
            self.vertical.lag_bonus = params.airdash.lag_bonus;
            self.walker.speed = Fx32::ZERO;
        }
        Orders {
            bomb: bomb_call,
            pod: pod_order,
            soul,
            ..Orders::gun(order)
        }
    }

    /// Le virage de l'élan dirigeable (`0x020F75E4`–`0x020F7698`) : l'écart d'angle entre la
    /// croix et l'orientation (`FX_Atan2(x, z)` de chacune, normalisées à plat), sur 16 bits,
    /// borné à `max` en valeur absolue, du signe de l'écart (> `0x8000` : négatif) ; puis
    /// `VEC_RotateY` et `NormalizeOrUp`.
    fn steer(&mut self, wish: Vec3, max: i16) {
        let wish = Vec3::new(wish.x, Fx32::ZERO, wish.z).normalize_or_up();
        let flat = Vec3::new(self.orientation.x, Fx32::ZERO, self.orientation.z).normalize_or_up();
        let a = i32::from(Angle::atan2(wish.x, wish.z).raw() as i16);
        let b = i32::from(Angle::atan2(flat.x, flat.z).raw());
        let gap = a.wrapping_sub(b);
        // |écart| sur 16 bits (`smulbb` par −1 si négatif), comparé avec le signe à `max`.
        let mut turn = i32::from((gap as i16).wrapping_abs() as u16);
        if turn > i32::from(max) {
            turn = i32::from(max);
        }
        if gap & 0xFFFF > 0x8000 {
            turn = -turn;
        }
        self.orientation = self
            .orientation
            .rotate_y(Angle::from_raw(turn as u16))
            .normalize_or_up();
    }

    /// Un pas d'airdash (`0x020F6D3C`) : préparation (rien ne change), puis élan (orientation
    /// × vitesse, tournée d'un angle nul autour de l'axe horizontal perpendiculaire : seuls les
    /// arrondis changent), puis un pas de fin. Ni gravité ni contrôle en l'air pendant ce temps.
    ///
    /// Le double saut (`0x020F6C28`, type 1) suit le même plan : la préparation, puis, au lieu
    /// de l'élan, un pas de fin qui lance le Robo vers le haut à `√(2·g·h)`.
    ///
    /// La transformation (`0x020F6EC4`, types 2 et 3) : [`Mover::transform_step`].
    #[allow(clippy::too_many_arguments)]
    fn airdash_step(
        &mut self,
        mut airdash: Airdash,
        wish: Vec3,
        target: Vec3,
        params: &MoverParams,
        flat_floor: bool,
        pad: Pad,
        gun: Option<(&Gun, &GunParams)>,
        bomb: Option<(&Bomb, &BombParams)>,
        pod: Option<(&Pod, &PodParams)>,
    ) -> Orders {
        let mut orders = Orders::default();
        if airdash.kind == AirdashKind::Transform {
            orders = self.transform_step(airdash, wish, target, params, pad, gun, bomb, pod);
        }
        let w = &mut self.walker;
        if airdash.kind == AirdashKind::Transform {
            // Fait par `transform_step`.
        } else if airdash.kind == AirdashKind::DoubleJump && airdash.prep_left <= 0 {
            // `0x020F6CA0`–`0x020F6D1C` : 2g (`(g << 13)` arrondi `>> 12`), fois la hauteur
            // (arrondi), racine (`FX_Sqrt`) ; puis retour à l'état normal, vitesse au sol
            // nulle, supplément de reprise (`S + 0x26` = `S + 0x3A1A`). Ni gravité ce pas-là.
            let g2 = params.jump.gravity.raw().wrapping_mul(2);
            let under_root = Fx32::from_raw(g2).mul_round(params.airdash.double_jump_height);
            w.velocity.y = under_root.sqrt();
            self.airdash = None;
            self.vertical.lag_bonus = params.airdash.lag_bonus;
            w.speed = Fx32::ZERO;
        } else if airdash.prep_left > 0 {
            self.rush_flag = airdash.kind == AirdashKind::Dash;
            airdash.prep_left -= 1;
            // La fin de la préparation : le son du double saut (`0x020F6C8C`) ou de l'élan
            // (`0x020F6DA0`).
            if airdash.prep_left < 1 {
                self.sounds.push(match airdash.kind {
                    AirdashKind::DoubleJump => RoboSound::Body2,
                    _ => RoboSound::Body2Again,
                });
            }
            self.airdash = Some(airdash);
        } else if airdash.dash_left != 0 {
            self.rush_flag = true;
            airdash.dash_left -= 1;
            self.airdash = Some(airdash);
            let dash = self.orientation.scale(params.airdash.dash_speed);
            let axis = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO).cross(self.orientation);
            // Angle `−[body + 0x1C0]` (`0x020F6E18`–`0x020F6E38`, EXP-025).
            w.velocity = dash.rotate_axis(axis, params.airdash.tilt).unwrap_or(dash);
        } else {
            // Fin : supplément de reprise posé pour l'atterrissage, vitesse au sol à 0 ; le drapeau
            // du dessin posé quand même.
            self.rush_flag = true;
            self.airdash = None;
            self.vertical.lag_bonus = params.airdash.lag_bonus;
            w.speed = Fx32::ZERO;
        }
        w.position += w.velocity;
        self.vertical.y = w.position.y;
        self.vertical.vy = w.velocity.y;
        if !flat_floor {
            // Dans une vraie arène, le suivi du sol fait la même chose (« bloqué » pendant
            // l'airdash, atterrissage au pas de fin) : voir `Mover::collide`.
            return orders;
        }
        // Le sol bloque la hauteur, sans atterrissage : drapeau, élan vertical et airdashes
        // restent tels quels, et l'airdash continue au ras du sol (relevé 17).
        if w.position.y < params.jump.floor {
            w.position.y = params.jump.floor;
        }
        self.vertical.y = w.position.y;
        self.vertical.vy = w.velocity.y;
        // Au pas de fin seulement, toucher le sol est un atterrissage (drapeau 1, airdashes
        // rendus, reprise d'après l'élan vertical du moment).
        if self.airdash.is_none() && w.position.y <= params.jump.floor {
            self.vertical.land(&params.jump);
            w.flag = 1;
            w.velocity.y = Fx32::ZERO;
            self.airdashes = params.airdash.count;
        }
        orders
    }
}

/// `S + 0x2C`, bits 0 et 1 : le sous-état 0 est prêt (en l'air, ou au sol hors reprise) ;
/// l'IA n'y saute (`AiJumpButtonReady`) qu'avec les deux, et n'y tire qu'avec le bit 1.
pub const SHOW_READY: u16 = 3;
/// `S + 0x2C`, bit `0x20` : le tronc des commandes est arrivé à son bout sans rien lancer
/// (l'attaque chargée de l'IA l'exige) ; avec `4` pistolet libre, `8` bombe libre, `0x10` un
/// pod disponible.
pub const SHOW_IDLE: u16 = 0x20;

/// Le tronc des commandes arrive à son bout (`0x020F6404`) : ni B (sans Select), ni R avec une
/// bombe libre, ni L avec un pod disponible (sans charge), ni X, ni toucher. La charge du pod,
/// qui le saute tout entier, est testée par l'appelant.
fn trunk_idle(
    pad: Pad,
    bomb: Option<(&Bomb, &BombParams)>,
    pod: Option<(&Pod, &PodParams)>,
) -> bool {
    let p = pad.pressed;
    let b = p.contains(Buttons::B) && !p.contains(Buttons::SELECT);
    let r = p.contains(Buttons::R) && bomb.is_some_and(|(bomb, _)| bomb.is_ready());
    let l = p.contains(Buttons::L)
        && pod.is_some_and(|(pod, params)| {
            u16::from(pod.in_flight) < params.max_in_flight && !params.charge
        });
    !b && !r && !l && !p.contains(Buttons::X) && !pad.touched
}

/// Ce que le bout du tronc ajoute (`0x020F6414`–`0x020F6460`).
fn idle_flags(
    gun: Option<(&Gun, &GunParams)>,
    bomb: Option<(&Bomb, &BombParams)>,
    pod: Option<(&Pod, &PodParams)>,
) -> u16 {
    let mut flags = SHOW_IDLE;
    if gun.is_some_and(|(gun, _)| !gun.is_busy()) {
        flags |= 4;
    }
    if bomb.is_some_and(|(bomb, _)| bomb.is_ready()) {
        flags |= 8;
    }
    if pod.is_some_and(|(pod, params)| u16::from(pod.in_flight) < params.max_in_flight) {
        flags |= 0x10;
    }
    flags
}
