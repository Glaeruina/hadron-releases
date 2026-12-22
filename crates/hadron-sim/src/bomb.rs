//! La bombe (Phase 8, sous-étape 2, EXP-028). Écrite à partir du code lu (`objdump`, rien de
//! copié) et vérifiée contre les relevés de `tools/bizhawk-lua/bomb_trace.lua`.
//!
//! Image : le pistolet tire droit ; la bombe est un obus. Quand on appuie sur R, un **curseur**
//! se pose au sol, sur le chemin vers l'adversaire ; quand on relâche R, un ou plusieurs
//! **obus** partent en cloche vers ce curseur. Chaque obus vit dans une **case** (4 cases) :
//! il vole, se pose parfois (une **mine**), puis **explose** en une à quatre **boules** qui
//! grandissent et blessent les Robos qu'elles touchent, le lanceur compris.
//!
//! Deux fonctions du jeu, deux méthodes ici :
//! - [`Bomb::call`] : ce que le Robo demande pendant son pas (`0x020EA8DC`) : commencer la
//!   visée (R appuyé) ou lancer (R relâché ; appelé à chaque pas jusqu'à la fin de la salve) ;
//! - [`Bomb::step`] : le pas de la bombe (`UpdateBomb`, `0x020EB25C`), appelé par la boucle du
//!   combat après le Robo : la visée qui suit, puis chaque case.
//!
//! L'objet bombe du jeu est en `S + 0x2E2C` (`0x5FC` octets, dernier mot : la fiche)
//! `[CRA][CONFIRMÉ EXP-028]`. On garde ses champs un pour un, avec leur taille, pour comparer
//! au bit près avec les relevés.
//!
//! Pas écrit (côté Robo ou dessin) : sons, animation du lancer (`0x020EBF98`), marque du curseur
//! sur le Robo (`[Robo + 0x74C]`, `[Robo + 0x760]`), effet de la charge (`0x020F06C8`),
//! `0x020E4FAC` à la fin d'une salve, `[[bombe + 0x5E4]]` remis à 0 quand une mine explose.
//!
//! Ce module ne connaît pas les fichiers : il reçoit des nombres ([`BombParams`]). La lecture
//! des fiches vit dans `hadron-assets`.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::collision::CollisionWorld;
use crate::hit::{Blow, HitParams, Mailbox};
use crate::sound::RoboSound;

/// Nombre de cases d'obus de l'objet bombe (`0x110` octets chacune, à partir de `+0x50`).
pub const SHELL_SLOTS: usize = 4;

/// Nombre de boules d'une explosion (40 octets chacune, à partir de `explosion + 0x1C`).
pub const BALL_SLOTS: usize = 4;

/// La verticale, `(0, 1, 0)` : le « haut » de départ des produits vectoriels du vol.
const UP_Y: Vec3 = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);

/// Le genre des coups de bombe (`AddHit`, 2ᵉ argument : 3) `[CRA][CONFIRMÉ EXP-028]`.
const BLAST_KIND: i16 = 3;

/// Le facteur 8.8 « 100 % » (256) des deux facteurs de charge d'un obus.
const FULL: u16 = 0x100;

/// Le marqueur « montée finie » d'une case (`case + 0x06` = `0xFF`).
const RISE_DONE: u16 = 0xFF;

/// La division entière du jeu (`0x02093D10`, vers zéro). Une division par 0 n'arrive dans les
/// fiches qu'avec un numérateur nul (pas de charge, ou un intervalle de boules nul au temps 0) :
/// on rend 0 `[HYPOTHÈSE, hors d'atteinte : un numérateur non nul n'apparaît dans aucune fiche]` (relevé 7 : facteurs de charge 256 avec `charge_steps` = 0, donc
/// `0 / 0` = 0 ; un numérateur non nul jamais vu).
pub(crate) fn div_int(a: i32, b: i32) -> i32 {
    if b == 0 { 0 } else { a.wrapping_div(b) }
}

/// Le reste de la même division (rendu en même temps par `0x02093D10`) ; 0 si `b` = 0
/// `[HYPOTHÈSE, hors d'atteinte : division par 0 jamais vue avec un numérateur non nul]` (voir [`div_int`]).
fn rem_int(a: i32, b: i32) -> i32 {
    if b == 0 { 0 } else { a.wrapping_rem(b) }
}

// ---- Réglages ------------------------------------------------------------------------------

/// Comment un obus courbe son arc (entrée d'obus du bloc, `hadron_formats::ShellParams`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ArcParams {
    /// Hauteur de la bosse, en fraction de la distance (entrée `+0x0C` : 0,5 pour la bombe
    /// standard). Ses 16 bits du bas servent aussi d'angle de départ (vers le haut).
    pub lift: Fx32,
    /// Déviation de la bosse sur le côté, en fraction de la distance (entrée `+0x10`). Ses 16
    /// bits du bas servent aussi d'angle de départ (autour de la verticale).
    pub sway: Fx32,
}

/// Une entrée d'obus d'un bloc de lancer : où il vise, comment se courbe son arc.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ShellParams {
    /// Décalage de la cible sur le côté (entrée `+0x00`).
    pub offset_side: Fx32,
    /// Ajouté à la hauteur de la cible (entrée `+0x04`).
    pub target_lift: Fx32,
    /// Décalage de la cible le long du chemin à plat (entrée `+0x08`).
    pub offset_along: Fx32,
    /// La bosse de l'arc (entrées `+0x0C`, `+0x10`).
    pub arc: ArcParams,
}

/// Ce que la visée lit dans un bloc de lancer de la fiche `bomb` (`hadron_formats::BombShot`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AimParams {
    /// Fraction du chemin, du point de départ à l'adversaire, où se pose le curseur (bloc
    /// `+0x0C`, 8.8 : 218 = 0,85 pour `BM_STANDARD` au sol).
    pub lead: u16,
    /// Le curseur se pose sur l'adversaire lui-même (bloc `+0x12` non nul).
    pub lock_on: bool,
}

/// L'explosion d'un bloc de lancer (`hadron_formats::BlastSheet`, bloc `+0x20`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BlastParams {
    /// Nombre de boules (`+0x00`, 1 pour la bombe standard, 3 pour `BM_WAVE`).
    pub balls: u16,
    /// Pas entre deux boules (`+0x02`).
    pub interval: u16,
    /// Pas de croissance (`+0x04`, 8), avant le facteur de taille de l'obus.
    pub grow: u16,
    /// Pas de tenue (`+0x06`, 10), idem.
    pub hold: u16,
    /// Rayon en fin de croissance (`+0x08`, 10,1).
    pub grown_radius: Fx32,
    /// Rayon en fin de tenue (`+0x0C`, 12,9).
    pub final_radius: Fx32,
    /// Hauteur du cylindre de touche (`+0x10`, 141).
    pub height: u16,
    /// La direction du coup va d'un Robo à l'autre, et non du centre de la boule (`+0x12`).
    pub from_owner: bool,
}

/// Un bloc de lancer (au sol ou en l'air), traduit de `hadron_formats::BombShot`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ThrowParams {
    /// Obus par salve (`+0x00`).
    pub shells_per_volley: i32,
    /// La visée charge-t-elle ? (`+0x04` non nul.)
    pub charge: bool,
    /// Pas de charge jusqu'au maximum (`+0x06`).
    pub charge_steps: u16,
    /// Facteur des dégâts à pleine charge, 8.8 (`+0x08`).
    pub charged_damage: u16,
    /// Facteur de la taille de l'explosion à pleine charge, 8.8 (`+0x0A`).
    pub charged_size: u16,
    /// Fraction 8.8 du chemin où se pose le curseur (`+0x0C`).
    pub lead: u16,
    /// Recharge après une salve, en pas (`+0x0E`).
    pub cooldown: u16,
    /// Délai d'explosion d'une mine, en pas (`+0x10`).
    pub fuse: u16,
    /// Curseur sur l'adversaire (`+0x12`).
    pub lock_on: bool,
    /// En fin d'arc, l'obus se pose (mine) au lieu de continuer tout droit (`+0x14`).
    pub after_arc: bool,
    /// Pas entre deux obus d'une salve (`+0x16`).
    pub interval: u16,
    /// Vitesse de l'obus par pas (`+0x18`).
    pub speed: Fx32,
    /// L'explosion (`+0x20`).
    pub blast: BlastParams,
    /// La fiche du coup (`+0x34`).
    pub hit: HitParams,
    /// Une entrée par obus de la salve (`+0x4C`).
    pub shells: [ShellParams; SHELL_SLOTS],
}

impl ThrowParams {
    /// Les deux champs que lit la visée.
    pub fn aim(&self) -> AimParams {
        AimParams {
            lead: self.lead,
            lock_on: self.lock_on,
        }
    }
}

/// Les réglages d'une bombe : deux blocs de lancer et trois champs de l'en-tête de la fiche.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BombParams {
    /// Rayon de la fusée de proximité (fiche `+0x90`, 10,0 pour `BM_STANDARD`).
    pub fuse_radius: Fx32,
    /// La saleté que chaque salve finie ajoute à la bombe (fiche `+0x2E`, `SoilRobo` genre 3).
    pub soil: u16,
    /// Le type des coups (`AddHit`), fiche `+0x97` ; 1 : lancer à plat, sans arc.
    pub class: u8,
    /// Le délai de la visée (`bombe + 0x12` au début de la visée) : 3 pas, lu par le jeu dans
    /// `[6ᵉ argument + 2]` (`0x020EA934`) ; d'où il vient est `[INCONNU]` (3 dans les 8 scènes
    /// du relevé 7).
    pub aim_delay: i16,
    /// `cmn001 + 0x4C` : l'IA lâche R (la bombe part) quand son curseur est à moins de cela
    /// de son point visé (`AiSteerPadToward`).
    pub ai_reach: Fx32,
    /// Le bloc au sol (fiche `+0x098`).
    pub ground: ThrowParams,
    /// Le bloc en l'air (fiche `+0x134`).
    pub air: ThrowParams,
}

impl BombParams {
    /// Le bloc du lancer au sol (`false`) ou en l'air (`true`).
    pub fn block(&self, air: bool) -> &ThrowParams {
        if air { &self.air } else { &self.ground }
    }
}

// ---- Les morceaux de calcul déjà vérifiés un par un (relevés 3 à 5) ------------------------

/// Le nombre de pas de l'arc, `N = |cible − départ| / vitesse` (`FX_Div`, `0x020EAD28`)
/// `[CRA][CONFIRMÉ EXP-028]` (code lu, relevé 4 : 9,77 pour le premier lancer).
pub fn arc_steps(start: Vec3, target: Vec3, speed: Fx32) -> Fx32 {
    (target - start).length().div(speed)
}

/// La position de l'obus au pas `step` de son arc (`0x020EB648`–`0x020EB7F8`)
/// `[CRA][CONFIRMÉ EXP-028]` (code lu, relevé 4).
///
/// Image : l'obus avance d'un pas régulier sur la droite qui va du départ à la cible
/// (`L × k / N`), et une bosse en demi-sinus le soulève (`L × sin(π k / N) × lift`) ; `sway`
/// pousse la même bosse sur le côté. Curiosité du jeu, gardée : la bosse prend la **partie
/// entière** de `N` (division entière), l'avancée le `N` complet ; au dernier pas entier, la
/// bosse est retombée à 0 alors que l'obus n'a pas fini la droite (92 % au premier lancer).
pub fn arc_position(start: Vec3, target: Vec3, steps: Fx32, step: u16, arc: &ArcParams) -> Vec3 {
    // La droite du départ à la cible (`VEC_Subtract`), sa longueur (`VEC_Mag`), sa direction.
    let line = target - start;
    let length = line.length();
    let along = line.normalize_or_up();
    // « Côté » = verticale × droite, normalisé ; « haut » = droite × côté (à angle droit des
    // deux, dans le plan vertical de la droite).
    let side = UP_Y.cross(along).normalize_or_up();
    let up = along.cross(side);
    // L'angle de la bosse : `k × 0x8000 / partie entière de N` (`0x02093D10`), gardé sur 16
    // bits : un demi-tour quand `k` atteint la partie entière.
    let whole = steps.raw() >> 12;
    let angle = div_int(i32::from(step) << 15, whole);
    let height = length * Angle::from_raw(angle as u16).sin();
    // L'avancée sur la droite : `L × k`, divisé par `N` (`FX_Div`).
    let progress = (length * Fx32::from_int(i32::from(step))).div(steps);
    let mut position = Vec3::mul_add(progress, along, start);
    position = Vec3::mul_add(height * arc.lift, up, position);
    Vec3::mul_add(height * arc.sway, side, position)
}

/// Les durées de croissance et de tenue d'une boule, multipliées par le facteur de taille de
/// l'obus (`0x020EA2C4` : `(d × f) >> 8`, gardé sur 16 bits).
fn scaled_times(size: u16, params: &BlastParams) -> (u16, u16) {
    let scale = |d: u16| ((u32::from(d) * u32::from(size)) >> 8) as u16;
    (scale(params.grow), scale(params.hold))
}

/// Le rayon d'une boule à l'âge `age`, avec le facteur de taille `size` de l'obus (8.8, 256
/// sans charge) (`0x020EA3EC`–`0x020EA4D8`) `[CRA][CONFIRMÉ EXP-028]` (code lu, relevé 5).
/// L'âge est celui d'avant le pas (il est compté après le test).
///
/// - croissance (`age ≤ grow`) : `age × grown / grow`, en **division entière** ;
/// - tenue : `grown + (final − grown) × t`, `t = FX_Div(age − grow, hold)`, produit arrondi ;
/// - puis le facteur de taille : `(rayon × size) >> 8`.
pub fn blast_radius(age: u16, size: u16, params: &BlastParams) -> Fx32 {
    let (grow, hold) = scaled_times(size, params);
    let grown = params.grown_radius;
    let radius = if age > grow {
        let t = Fx32::from_int(i32::from(age - grow)).div(Fx32::from_int(i32::from(hold)));
        grown + (params.final_radius - grown) * t
    } else {
        Fx32::from_raw(div_int(
            grown.raw().wrapping_mul(i32::from(age)),
            i32::from(grow),
        ))
    };
    Fx32::from_raw(radius.raw().wrapping_mul(i32::from(size)) >> 8)
}

/// La boule (centre `ball`, rayon `radius`) atteint-elle un Robo (centre `center`, rayon de
/// touche `robot_radius`) ? (`0x020EA504`–`0x020EA5A8`, même test pour le lanceur)
/// `[CRA][CONFIRMÉ EXP-028]` (code lu, relevé 5).
///
/// Image : un **cylindre** debout autour du centre de la boule. À plat, l'écart doit être plus
/// petit que la somme des rayons (carrés comparés, chaque carré arrondi à part) ; en hauteur,
/// plus petit que `robot_radius + radius × (height + 128) / 256`.
pub fn blast_reaches(
    ball: Vec3,
    radius: Fx32,
    center: Vec3,
    robot_radius: Fx32,
    height: u16,
) -> bool {
    let v = center - ball;
    let flat = v.z * v.z + v.x * v.x;
    let reach = robot_radius + radius;
    if flat >= reach * reach {
        return false;
    }
    // `0x02033F38` : valeur absolue ; le produit `radius × (height + 128)` sur 32 bits, `>> 8`.
    let tall = robot_radius.raw() + ((radius.raw().wrapping_mul(i32::from(height) + 0x80)) >> 8);
    tall > v.y.raw().wrapping_abs()
}

/// Hauteur d'où part le fil à plomb, et où il s'arrête (±256,0, `0x020EA9A8`).
const PLUMB: Fx32 = Fx32::from_int(256);

/// Le fil à plomb (`0x0202F650`) de (x, +256, z) à (x, −256, z) : la hauteur du point touché
/// (déjà reculé de 0,1 vers le haut) plus 1,0, ou `None` si rien n'est dessous.
fn plumb(world: &CollisionWorld, at: Vec3) -> Option<Fx32> {
    let from = Vec3::new(at.x, PLUMB, at.z);
    let to = Vec3::new(at.x, Fx32::ZERO - PLUMB, at.z);
    world.cast_ray(from, to).map(|hit| hit.point.y + Fx32::ONE)
}

/// Le point visé au début de la visée (R appuyé, `0x020EA8DC` en mode 0 ou 1)
/// `[CRA][CONFIRMÉ EXP-028]` (code lu `0x020EA944`–`0x020EAA10`, relevé 2).
///
/// - `start` : le point de départ de la bombe (`bombe + 0x3C`) ;
/// - `target` : la position de l'adversaire (`[S + 0x3AC8] + 0x70`).
///
/// Image : on se place à `lead` du chemin vers l'adversaire (85 % pour la bombe standard), puis
/// on laisse tomber un fil à plomb de très haut à très bas : le curseur se pose 1,0 au-dessus
/// du premier sol touché. Si le fil ne touche rien (hors de l'arène), le curseur se pose sur
/// l'adversaire.
pub fn aim_point(start: Vec3, target: Vec3, params: &AimParams, world: &CollisionWorld) -> Vec3 {
    // Bloc +0x12 non nul : directement sur l'adversaire (`0x020EA954`–`0x020EA964`).
    if params.lock_on {
        return target;
    }
    // La fraction : le `u16` du bloc décalé de 12 vers la gauche puis de 8 vers la droite
    // (arithmétique), soit `lead × 16` en `fx32` : 218 → 3 488 ≈ 0,85.
    let t = Fx32::from_raw((i32::from(params.lead) << 12) >> 8);
    // `VEC_Lerp` (`0x020352C8`) : `départ × (1 − t) + adversaire × t`, chaque produit arrondi.
    let mut cursor = start.lerp(target, t);
    match plumb(world, cursor) {
        // Touché : seule la hauteur change, 1,0 au-dessus du point touché.
        Some(y) => cursor.y = y,
        // Rien dessous : sur l'adversaire.
        None => cursor = target,
    }
    cursor
}

// ---- L'objet bombe -------------------------------------------------------------------------

/// Un Robo tel que la bombe le voit : son centre (`objet du Robo + 4`) et le rayon de sa
/// sphère de touche (fiche `body + 0x23C`) ; c'est ce que rend `0x020E5104`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: Fx32,
}

/// Ce que la bombe lit hors d'elle pendant un pas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Surroundings {
    /// Notre Robo, le lanceur (`[bombe + 0x48]`).
    pub own: Sphere,
    /// L'adversaire (`[bombe + 0x4C]`).
    pub foe: Sphere,
    /// La position de l'adversaire (ses pieds, `[S + 0x3AC8] + 0x70`) : le curseur s'en sert.
    pub foe_position: Vec3,
    /// En l'air (5ᵉ argument d'`UpdateBomb`) : choisit le bloc de la charge pendant la visée.
    pub airborne: bool,
    /// Ce qui pousse le curseur pendant la visée : un vecteur (`[[bombe + 0x2C]]`) et sa vitesse
    /// (`[r1 + 0x4C]`, 4,0) `[HYPOTHÈSE, hors d'atteinte : nuls dans tous les relevés]` : la croix.
    pub cursor_push: Vec3,
    pub cursor_speed: Fx32,
}

/// Les deux boîtes aux lettres que remplit une explosion, et l'attaque du lanceur.
#[derive(Debug)]
pub struct Victims<'a> {
    /// Notre attaque effective à la bombe (`s16 [objet + 0x79E]`, EXP-007).
    pub attack: i32,
    /// La boîte de notre Robo : la bombe peut blesser son lanceur.
    pub own: &'a mut Mailbox,
    /// La boîte de l'adversaire.
    pub foe: &'a mut Mailbox,
}

/// Ce que le Robo demande à sa bombe (`0x020EA8DC`, 3ᵉ argument).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BombCall {
    /// Mode 0 ou 1 : R appuyé, au sol ou en l'air : la visée commence.
    Aim { air: bool },
    /// Mode 2 ou 3 : lancer (au sol ou en l'air), redemandé à chaque pas jusqu'à la fin de
    /// la salve.
    Throw { air: bool },
}

/// L'état d'une case d'obus (`case + 0x00`) `[CRA][CONFIRMÉ EXP-028]` (relevés 5 et 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ShellState {
    /// 0 : libre.
    #[default]
    Free,
    /// 1 : en vol.
    Flying,
    /// 2 : posé (une mine).
    Laid,
    /// 3 : explosion.
    Blasting,
}

impl ShellState {
    /// La valeur du jeu.
    pub fn raw(self) -> u16 {
        match self {
            ShellState::Free => 0,
            ShellState::Flying => 1,
            ShellState::Laid => 2,
            ShellState::Blasting => 3,
        }
    }

    /// Depuis la valeur du jeu (`None` pour une valeur inconnue).
    pub fn from_raw(raw: u16) -> Option<ShellState> {
        Some(match raw {
            0 => ShellState::Free,
            1 => ShellState::Flying,
            2 => ShellState::Laid,
            3 => ShellState::Blasting,
            _ => return None,
        })
    }
}

/// Une boule d'explosion (40 octets à partir de `explosion + 0x1C`), champ pour champ.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ball {
    /// `+0x00` : active.
    pub active: bool,
    /// `+0x02` : bits « déjà touché » : 1 l'adversaire, 2 le lanceur.
    pub touched: u16,
    /// `+0x04` : âge, en pas.
    pub age: u16,
    /// `+0x08` : rayon (avec le facteur de taille).
    pub radius: Fx32,
    /// `+0x0C` : centre (celui de l'explosion à la naissance de la boule).
    pub center: Vec3,
    /// `+0x18` : échelle du dessin (0 → 25 pendant la croissance, 25 → 50 pendant la tenue)
    /// (vérifié : c'est l'image de l'animation de la boule, code lu `DrawBombs` ; juge
    /// `bullet_frames::bombs_and_pods_draw_like_the_game`).
    pub draw_frame: Fx32,
    /// `+0x1C` : la même, recopiée.
    pub draw_frame_copy: Fx32,
    /// `+0x20` : un cylindre (`0x020F110C`) : le rayon, et le rayon × hauteur / 256 : la taille de la boule dessinée (`projectiles.rs`).
    pub cylinder: [Fx32; 2],
}

/// L'explosion d'une case (`case + 0x50`, `0x020EA770` la prépare), champ pour champ.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Blast {
    /// `+0x00` : active.
    pub active: bool,
    /// `+0x02` : pas écoulés.
    pub time: u16,
    /// `+0x04` : centre ; il avance de `velocity` à chaque pas.
    pub center: Vec3,
    /// `+0x10` : vitesse (la direction de l'obus mise à plat, × sa vitesse).
    pub velocity: Vec3,
    /// `+0x1C` : les boules.
    pub balls: [Ball; BALL_SLOTS],
}

impl Blast {
    /// L'explosion commence (`0x020EA770`) : active, temps 0, centre et vitesse recopiés,
    /// boules éteintes (le reste de chaque boule est gardé) `[CRA]` (code lu, EXP-030).
    pub fn start(&mut self, center: Vec3, velocity: Vec3) {
        *self = Blast {
            active: true,
            time: 0,
            center,
            velocity,
            balls: self.balls.map(|ball| Ball {
                active: false,
                ..ball
            }),
        };
    }

    /// L'explosion telle qu'elle est dans la mémoire du jeu (`0xBC` octets, petit-boutiste),
    /// `b` commençant à son premier octet ; pour les relevés de la bombe et du pod.
    pub fn from_memory(b: &[u8]) -> Blast {
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let fx_at = |o: usize| Fx32::from_raw(i32_at(o));
        let vec_at = |o: usize| Vec3::from_raw([i32_at(o), i32_at(o + 4), i32_at(o + 8)]);
        let ball = |o: usize| Ball {
            active: u16_at(o) != 0,
            touched: u16_at(o + 2),
            age: u16_at(o + 4),
            radius: fx_at(o + 8),
            center: vec_at(o + 0xC),
            draw_frame: fx_at(o + 0x18),
            draw_frame_copy: fx_at(o + 0x1C),
            cylinder: [fx_at(o + 0x20), fx_at(o + 0x24)],
        };
        Blast {
            active: u16_at(0) != 0,
            time: u16_at(2),
            center: vec_at(4),
            velocity: vec_at(0x10),
            balls: std::array::from_fn(|j| ball(0x1C + 40 * j)),
        }
    }
}

/// Une case d'obus (`0x110` octets à partir de `bombe + 0x50`), champ pour champ.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Shell {
    /// `+0x00` : état.
    pub state: ShellState,
    /// `+0x02` : rang de l'obus dans sa salve (choisit son entrée dans le bloc).
    pub index: u16,
    /// `+0x04` : mis à 0 au lancer ; jamais vu non nul `[INCONNU]`.
    pub field_04: u16,
    /// `+0x06` : montée verticale après un mur : pas restants, `0xFF` quand elle est finie.
    pub rise: u16,
    /// `+0x08` : facteur des dégâts, 8.8 (256 sans charge).
    pub damage_scale: u16,
    /// `+0x0A` : facteur de taille de l'explosion, 8.8 (256 sans charge).
    pub size: u16,
    /// `+0x0C` : pas de l'arc, `k`.
    pub step: u16,
    /// `+0x0E` : compteur de la mine (remis à 0 à la pose).
    pub timer: u16,
    /// `+0x10` : nombre de pas de l'arc, `N`.
    pub steps: Fx32,
    /// `+0x14` : position.
    pub position: Vec3,
    /// `+0x20` : direction (de longueur quelconque au lancer, 1 en vol).
    pub direction: Vec3,
    /// `+0x2C` : départ de l'arc.
    pub start: Vec3,
    /// `+0x38` : cible de l'arc.
    pub target: Vec3,
    /// `+0x44` : `(0, 1, 0)`, posé au lancer ; jamais lu par la bombe `[INCONNU]`.
    pub up: Vec3,
    /// `+0x50` : l'explosion.
    pub blast: Blast,
    /// `+0x10C` : son bloc de fiche : `true` pour le bloc en l'air.
    pub air: bool,
}

/// L'objet bombe (`S + 0x2E2C`) : l'en-tête, champ pour champ, puis les quatre cases.
/// Les champs `+0x00..+0x07`, `+0x16..+0x1B` ne bougent jamais dans les relevés ; `+0x2C`,
/// `+0x48`, `+0x4C` sont des pointeurs (voir [`Surroundings`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Bomb {
    /// `+0x08` : obus déjà lancés dans la salve en cours.
    pub fired: i16,
    /// `+0x0A` : décompte avant l'obus suivant de la salve.
    pub shell_wait: i16,
    /// `+0x0C` : 1 pendant un lancer.
    pub throwing: u16,
    /// `+0x0E` : compteur de pas (augmenté à chaque pas).
    pub clock: u16,
    /// `+0x10` : 1 pendant la visée.
    pub aiming: u16,
    /// `+0x12` : décompte : délai de la visée, puis recharge après une salve.
    pub cooldown: u16,
    /// `+0x14` : charge de la visée.
    pub charge: u16,
    /// `+0x1C` : la recharge de la dernière salve, gardée tant que le décompte court.
    pub last_cooldown: i32,
    /// `+0x20` : recul : l'opposé de la direction de départ du dernier obus.
    pub recoil: Vec3,
    /// `+0x30` : le curseur de la visée.
    pub cursor: Vec3,
    /// `+0x3C` : le point de départ des obus. Écrit **hors de la bombe**, à chaque pas, entre
    /// le Robo et `UpdateBomb` : la poignée de la bombe sur le Robo (case 30, le coude gauche) `[CONFIRMÉ EXP-028]` (relevé 7, sonde `bomb_start_writers.lua`).
    pub start: Vec3,
    /// `+0x50` : les cases d'obus.
    pub shells: [Shell; SHELL_SLOTS],
}

impl Bomb {
    /// La bombe peut-elle viser ? (`0x020EA8AC` : faux pendant le délai et la recharge.)
    pub fn is_ready(&self) -> bool {
        self.cooldown == 0
    }

    /// L'objet tel qu'il est dans la mémoire du jeu (`0x5FC` octets, petit-boutiste), pour les
    /// relevés : chaque champ lu à son décalage. Le dernier mot (`+0x5F8`) donne l'adresse de
    /// la fiche, dont le bloc « air » (`+0x134`) dit le bloc de chaque case (`case + 0x10C`).
    pub fn from_memory(b: &[u8]) -> Bomb {
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let fx_at = |o: usize| Fx32::from_raw(i32_at(o));
        let vec_at = |o: usize| Vec3::from_raw([i32_at(o), i32_at(o + 4), i32_at(o + 8)]);
        let air_block = i32_at(0x5F8).wrapping_add(0x134);
        let shell = |o: usize| Shell {
            state: ShellState::from_raw(u16_at(o)).expect("état de case connu"),
            index: u16_at(o + 2),
            field_04: u16_at(o + 4),
            rise: u16_at(o + 6),
            damage_scale: u16_at(o + 8),
            size: u16_at(o + 0xA),
            step: u16_at(o + 0xC),
            timer: u16_at(o + 0xE),
            steps: fx_at(o + 0x10),
            position: vec_at(o + 0x14),
            direction: vec_at(o + 0x20),
            start: vec_at(o + 0x2C),
            target: vec_at(o + 0x38),
            up: vec_at(o + 0x44),
            blast: Blast::from_memory(&b[o + 0x50..]),
            air: i32_at(o + 0x10C) == air_block,
        };
        Bomb {
            fired: u16_at(8) as i16,
            shell_wait: u16_at(0xA) as i16,
            throwing: u16_at(0xC),
            clock: u16_at(0xE),
            aiming: u16_at(0x10),
            cooldown: u16_at(0x12),
            charge: u16_at(0x14),
            last_cooldown: i32_at(0x1C),
            recoil: vec_at(0x20),
            cursor: vec_at(0x30),
            start: vec_at(0x3C),
            shells: std::array::from_fn(|i| shell(0x50 + 0x110 * i)),
        }
    }

    /// Abandonne la visée et le lancer en cours (`0x020EA8C0`) : obus lancés, décompte entre
    /// obus, visée et lancer remis à 0 ; les obus déjà partis continuent. Le Robo l'appelle
    /// quand il est touché (`0x020F8878`, avec l'annulation du tir) `[CRA]` (code lu ; relevé 8).
    pub fn abort(&mut self) {
        self.fired = 0;
        self.shell_wait = 0;
        self.aiming = 0;
        self.throwing = 0;
    }

    /// Ce que le Robo demande (`0x020EA8DC`) `[CRA]` code lu ; visée et lancer
    /// `[CONFIRMÉ EXP-028]` (relevés 3 et 7). Rend `true` quand le dernier obus de la salve
    /// vient de partir : le jeu salit alors la bombe (`SoilRobo` genre 3, EXP-062).
    pub fn call(
        &mut self,
        call: BombCall,
        params: &BombParams,
        around: &Surroundings,
        world: &CollisionWorld,
        sounds: &mut Vec<RoboSound>,
    ) -> bool {
        if self.aiming == 0 {
            self.charge = 0;
            match call {
                // Commencer la visée : seulement si la recharge est finie.
                BombCall::Aim { air } if self.cooldown == 0 => {
                    self.begin_aim(air, params, around, world)
                }
                BombCall::Aim { .. } => {}
                // Lancer sans visée (R relâché pendant la recharge) : tout est remis à zéro
                // (`0x020EA8C0`), et le décompte des obus vaut −1.
                BombCall::Throw { .. } => {
                    self.abort();
                    self.shell_wait = -1;
                }
            }
            return false;
        }
        // En visée : un lancer, ou la suite d'un lancer commencé (`+0x0C` non nul ; un appel
        // « visée » continue alors le lancer avec le bloc au sol).
        let air = match call {
            BombCall::Throw { air } => air,
            BombCall::Aim { .. } if self.throwing != 0 => false,
            BombCall::Aim { .. } => return false,
        };
        self.throw(air, params, around, world, sounds)
    }

    /// Le début de la visée (`0x020EA908`–`0x020EAA14`).
    fn begin_aim(
        &mut self,
        air: bool,
        params: &BombParams,
        around: &Surroundings,
        world: &CollisionWorld,
    ) {
        self.aiming = 1;
        self.cooldown = params.aim_delay as u16;
        let block = params.block(air);
        self.cursor = aim_point(self.start, around.foe_position, &block.aim(), world);
    }

    /// Le lancer (`0x020EAA54`–`0x020EAEB4`) : fait partir les obus de la salve qui sont prêts.
    /// Rend `true` si la salve vient de finir.
    fn throw(
        &mut self,
        air: bool,
        params: &BombParams,
        around: &Surroundings,
        world: &CollisionWorld,
        sounds: &mut Vec<RoboSound>,
    ) -> bool {
        let mut salvo_done = false;
        let block = params.block(air);
        self.throwing = 1;
        // Le point de lancer : le départ, sauf si un mur le sépare du centre du Robo (le point
        // touché, alors).
        let launch = world
            .cast_ray(around.own.center, self.start)
            .map_or(self.start, |hit| hit.point);
        let mut index = self.fired;
        while i32::from(index) < block.shells_per_volley {
            // Pas encore l'heure de l'obus suivant, ou plus de case libre : on attendra.
            if self.shell_wait > 0 {
                break;
            }
            let Some(slot) = self.shells.iter().position(|s| s.state == ShellState::Free) else {
                break;
            };
            let entry = block.shells[(index as usize) % SHELL_SLOTS];
            let shell = &mut self.shells[slot];
            shell.state = ShellState::Flying;
            shell.air = air;
            shell.position = launch;
            shell.up = UP_Y;
            shell.start = launch;
            shell.index = index as u16;
            shell.field_04 = 0;
            shell.rise = 0;
            // Les deux facteurs de charge : `256 + (plein − 256) × charge / pas de charge`.
            let charged = |full: u16| {
                let gain = (i32::from(full) - i32::from(FULL)).wrapping_mul(i32::from(self.charge));
                (div_int(gain, i32::from(block.charge_steps)) + i32::from(FULL)) as u16
            };
            shell.size = charged(block.charged_size);
            shell.damage_scale = charged(block.charged_damage);
            // La cible : le curseur, décalé sur le côté, en hauteur, puis le long du chemin à plat.
            let line = self.cursor - shell.start;
            shell.direction = line;
            let flat = Vec3::new(line.x, Fx32::ZERO, line.z).normalize_or_up();
            let side = flat.rotate_y(Angle::from_raw(0x4000));
            let mut target = Vec3::mul_add(entry.offset_side, side, self.cursor);
            target.y += entry.target_lift;
            shell.target = Vec3::mul_add(entry.offset_along, flat, target);
            shell.steps = arc_steps(shell.start, shell.target, block.speed);
            shell.step = 0;
            if shell.steps < Fx32::ONE {
                // Moins d'un pas d'arc : l'obus part vers le bas, le pas posé à 6 (au-delà de 5 :
                // au premier contact, il se pose) `[HYPOTHÈSE, hors d'atteinte : code lu, chemin jamais relevé]`.
                shell.step = 6;
                shell.direction.y = Fx32::ZERO - block.speed;
            } else {
                // La direction de départ : la droite vers le curseur, levée autour de l'axe « côté »
                // (16 bits du bas de `lift`), puis tournée autour de la verticale (de `sway`).
                let pitch = Angle::from_raw(entry.arc.lift.raw() as u16);
                if let Some(raised) = shell.direction.rotate_axis(side, pitch) {
                    shell.direction = raised;
                }
                shell.direction = shell
                    .direction
                    .rotate_y(Angle::from_raw(entry.arc.sway.raw() as u16));
            }
            self.recoil = shell.direction.scale(Fx32::ZERO - Fx32::ONE);
            // Le son du lancer, à chaque obus (`0x020EADC8`).
            sounds.push(RoboSound::BombFire);
            self.shell_wait = block.interval as i16;
            self.fired += 1;
            if i32::from(self.fired) >= block.shells_per_volley {
                // Fin de la salve : la visée s'arrête, la recharge commence.
                salvo_done = true;
                self.aiming = 0;
                self.last_cooldown = i32::from(block.cooldown);
                self.cooldown = block.cooldown;
                self.fired = 0;
                self.shell_wait = 0;
                self.throwing = 0;
                self.charge = 0;
            }
            if params.class == 1 {
                // Lancer à plat : l'obus part déjà avancé, sans arc (`N` = 0) `[HYPOTHÈSE, hors d'atteinte :
                // code lu, chemin jamais relevé]`.
                shell.direction.y = Fx32::ZERO;
                shell.direction = shell.direction.normalize_or_up();
                shell.position = Vec3::mul_add(entry.offset_along, shell.direction, shell.position);
                shell.position.y += entry.target_lift;
                shell.steps = Fx32::ZERO;
            }
            index += 1;
        }
        self.shell_wait -= 1;
        salvo_done
    }

    /// Un pas d'`UpdateBomb` (`0x020EB25C`) : la visée suit (charge, curseur), puis chaque case
    /// d'obus fait son pas ; enfin les décomptes. `[CRA]` code lu ; `[CONFIRMÉ EXP-028]` pour
    /// les chemins relevés (relevé 7).
    ///
    /// Rend la charge que ce pas a passée au halo de charge (voir [`Bomb::charge_aim`]) : le
    /// jeu le dessine à ce moment-là, au point de départ [`Bomb::start`].
    pub fn step(
        &mut self,
        params: &BombParams,
        around: &Surroundings,
        world: &CollisionWorld,
        victims: &mut Victims<'_>,
        sounds: &mut Vec<RoboSound>,
    ) -> Option<u16> {
        let mut glow = None;
        if self.aiming == 1 {
            if self.cooldown == 0 {
                glow = self.charge_aim(params.block(around.airborne));
                self.follow_aim(params, around, world);
            } else {
                self.cooldown -= 1;
            }
            // Le son du curseur, un pas sur quatre, délai compris (`0x020EB4E8`).
            if self.clock & 3 == 0 {
                sounds.push(RoboSound::BombCursor);
            }
        }
        for slot in 0..SHELL_SLOTS {
            let shell = &mut self.shells[slot];
            let block = params.block(shell.air);
            match shell.state {
                ShellState::Free => {}
                ShellState::Flying => fly(shell, block, params, around, world, sounds),
                ShellState::Laid => lie(shell, block, params, around),
                ShellState::Blasting => {
                    // Le son de l'explosion, à chaque boule née (`0x020EBBC4`).
                    let born = blast_step(
                        &mut shell.blast,
                        &block.blast,
                        shell.size,
                        shell.damage_scale,
                        params.class,
                        &block.hit,
                        BLAST_KIND,
                        around.own,
                        around.foe,
                        victims,
                    );
                    if born {
                        sounds.push(RoboSound::BombBlast);
                    }
                    if !shell.blast.active {
                        shell.state = ShellState::Free;
                    }
                }
            }
        }
        if self.cooldown != 0 {
            self.cooldown -= 1;
        } else {
            self.last_cooldown = 0;
        }
        self.clock = self.clock.wrapping_add(1);
        glow
    }

    /// Pendant la visée, après le délai, si le bloc charge (`+0x9C`) : la charge monte d'un cran
    /// (`0x020EB2B8`–`0x020EB2E8`). Le jeu appelle `ChargeEffect` **entre** la montée et le
    /// plafond (`strhih` après l'appel) : rend cette charge-là, qui vaut `charge_steps + 1` à
    /// pleine charge `[CRA][code lu]`.
    fn charge_aim(&mut self, block: &ThrowParams) -> Option<u16> {
        if !block.charge {
            return None;
        }
        self.charge = self.charge.wrapping_add(1);
        let glow = self.charge;
        self.charge = self.charge.min(block.charge_steps);
        Some(glow)
    }

    /// Pendant la visée, après le délai et la charge : le curseur suit l'adversaire
    /// (`lock_on`) ou est poussé, glisse le long du contour de l'arène, et retombe au sol
    /// (`0x020EB2EC`–`0x020EB49C`).
    fn follow_aim(&mut self, params: &BombParams, around: &Surroundings, world: &CollisionWorld) {
        let block = params.block(around.airborne);
        if block.lock_on {
            self.cursor = around.foe_position;
            return;
        }
        // Le curseur poussé, puis le segment de l'ancien au nouveau, tous deux 16,0 plus haut.
        let lift = Fx32::from_int(16);
        let mut old = self.cursor;
        let mut moved = Vec3::mul_add(around.cursor_speed, around.cursor_push, self.cursor);
        old.y += lift;
        moved.y += lift;
        if let Some(hit) = world.cast_ray(old, moved)
            && world.objects[hit.object].is_area()
        {
            // Contre le contour de l'arène : on garde la part du mouvement le long du mur.
            let tangent = UP_Y.cross(hit.normal).normalize_or_up();
            moved = Vec3::mul_add(tangent.dot(moved - old), tangent, old);
            if world.cast_ray(old, moved).is_some() {
                moved = old;
            }
        }
        if let Some(y) = plumb(world, moved) {
            self.cursor = Vec3::new(moved.x, y, moved.z);
        }
    }
}

/// Le pas d'une case en vol (`0x020EB5B4`–`0x020EBA8C`).
fn fly(
    shell: &mut Shell,
    block: &ThrowParams,
    params: &BombParams,
    around: &Surroundings,
    world: &CollisionWorld,
    sounds: &mut Vec<RoboSound>,
) {
    let old = shell.position;
    if shell.rise != RISE_DONE && shell.rise != 0 {
        // Montée verticale après un mur : tout droit vers le haut, et l'arc repartira d'ici.
        shell.rise -= 1;
        if shell.rise == 0 {
            shell.rise = RISE_DONE;
        }
        shell.direction = UP_Y;
        shell.position = Vec3::mul_add(block.speed, shell.direction, shell.position);
        shell.start = shell.position;
    } else if (i32::from(shell.step) << 12) < shell.steps.raw() {
        // Un pas d'arc.
        shell.step += 1;
        let entry = block.shells[(shell.index as usize) % SHELL_SLOTS];
        shell.position = arc_position(
            shell.start,
            shell.target,
            shell.steps,
            shell.step,
            &entry.arc,
        );
        shell.direction = (shell.position - old).normalize_or_up();
    } else if block.after_arc {
        // Fin d'arc : l'obus se pose.
        shell.state = ShellState::Laid;
    } else {
        // Fin d'arc : tout droit.
        shell.position = Vec3::mul_add(block.speed, shell.direction, shell.position);
        shell.step = shell.step.wrapping_add(1);
    }

    // Le segment parcouru pendant ce pas.
    let moved_to = shell.position;
    match world.cast_ray(old, moved_to) {
        Some(hit) => {
            let steep = hit.normal.y.raw() > 0x800 || hit.normal.y.raw() < -0x800;
            if shell.step > 5 || steep || shell.rise == RISE_DONE {
                // Un sol (ou un mur tard dans l'arc) : l'obus se pose à la hauteur du contact.
                shell.state = ShellState::Laid;
                shell.position.y = hit.point.y;
                shell.timer = 0;
            } else {
                // Un mur tôt dans l'arc : l'obus se colle au mur et montera tout droit.
                shell.position = hit.point;
                if shell.rise == 0 {
                    let rise = Fx32::from_int(10).div(block.speed).raw() >> 12;
                    shell.rise = rise as u16;
                }
                shell.step = 0;
            }
        }
        // Tombé sous l'arène : posé.
        None if shell.position.y < Fx32::from_int(-32) => {
            shell.state = ShellState::Laid;
            shell.timer = 0;
        }
        None => {}
    }

    // La fusée de proximité : près du centre de l'adversaire, l'obus explose.
    if (around.foe.center - shell.position).length() < params.fuse_radius {
        shell.timer = 0;
        explode(shell, block);
        // Le son de l'explosion (`0x020EBA18`).
        sounds.push(RoboSound::BombBlast);
    }
    // Un obus sans arc (`N` ≈ 0) explose dès qu'il est au-dessus de 0 (comparaison du pas `k`
    // avec `N` brut, `0x020EBA28`) `[HYPOTHÈSE, hors d'atteinte : code lu, chemin jamais relevé]`.
    if moved_to.y > Fx32::ZERO && i32::from(shell.step) >= shell.steps.raw() {
        shell.timer = 0;
        explode(shell, block);
        // `0x020EBA88`.
        sounds.push(RoboSound::BombBlast);
    }
}

/// Le pas d'une mine (`0x020EBA90`–`0x020EBB68`) : elle explose si un des deux Robos
/// s'approche à moins du rayon de la fusée, ou quand son compteur dépasse `fuse`.
fn lie(shell: &mut Shell, block: &ThrowParams, params: &BombParams, around: &Surroundings) {
    let near = |robot: &Sphere| (robot.center - shell.position).length() < params.fuse_radius;
    if !near(&around.own) && !near(&around.foe) {
        let elapsed = shell.timer;
        shell.timer = shell.timer.wrapping_add(1);
        if elapsed < block.fuse {
            return;
        }
    }
    explode(shell, block);
}

/// L'obus explose : direction mise à plat × vitesse, état 3, explosion préparée
/// (`0x020EA770`).
fn explode(shell: &mut Shell, block: &ThrowParams) {
    shell.state = ShellState::Blasting;
    shell.direction.y = Fx32::ZERO;
    shell.direction = shell.direction.normalize_or_up().scale(block.speed);
    shell.blast.start(shell.position, shell.direction);
}

/// Un pas d'explosion (`0x020EA2A4`) : une boule naît tous les `interval` pas, le centre
/// avance, chaque boule grandit puis tient, et touche au plus une fois chaque Robo.
///
/// Le même code sert aux pods (EXP-030) : `kind` est le genre des coups passé à `AddHit`
/// (3 pour la bombe, 4 pour le pod), `own` le lanceur, `foe` l'adversaire.
///
/// Rend `true` au pas où une boule naît : l'appelant demande alors le son de l'explosion
/// (`BombExplosionStep` rend 1, EXP-057).
#[allow(clippy::too_many_arguments)]
pub(crate) fn blast_step(
    blast: &mut Blast,
    params: &BlastParams,
    size: u16,
    damage_scale: u16,
    class: u8,
    hit: &HitParams,
    kind: i16,
    own: Sphere,
    foe: Sphere,
    victims: &mut Victims<'_>,
) -> bool {
    let (grow, hold) = scaled_times(size, params);
    let births = (i32::from(params.balls) - 1).wrapping_mul(i32::from(params.interval));
    let end = births + i32::from(grow) + i32::from(hold);
    let time = i32::from(blast.time);
    if time > end {
        blast.active = false;
        return false;
    }
    // Une naissance tous les `interval` pas, tant qu'il en reste.
    let born = time <= births && rem_int(time, i32::from(params.interval)) == 0;
    if born {
        let index = div_int(time, i32::from(params.interval)) as usize;
        if let Some(ball) = blast.balls.get_mut(index) {
            *ball = Ball {
                active: true,
                touched: 0,
                age: 0,
                radius: Fx32::ZERO,
                center: blast.center,
                draw_frame: Fx32::ZERO,
                draw_frame_copy: Fx32::ZERO,
                cylinder: ball.cylinder,
            };
        }
    }
    blast.center += blast.velocity;
    blast.time = blast.time.wrapping_add(1);

    for ball in blast.balls.iter_mut().filter(|b| b.active) {
        let age = ball.age;
        ball.draw_frame = if age > grow {
            let t = Fx32::from_int(i32::from(age - grow)).div(Fx32::from_int(i32::from(hold)));
            t * Fx32::from_int(25) + Fx32::from_int(25)
        } else {
            Fx32::from_int(i32::from(age)).div(Fx32::from_int(i32::from(grow))) * Fx32::from_int(25)
        };
        ball.draw_frame_copy = ball.draw_frame;
        ball.radius = blast_radius(age, size, params);
        ball.cylinder = [
            ball.radius,
            Fx32::from_raw(ball.radius.raw().wrapping_mul(i32::from(params.height)) >> 8),
        ];
        // L'adversaire (bit 1), puis le lanceur (bit 2).
        let pairs = [(1, foe, own), (2, own, foe)];
        for (bit, robot, other) in pairs {
            if ball.touched & bit != 0
                || !blast_reaches(
                    ball.center,
                    ball.radius,
                    robot.center,
                    robot.radius,
                    params.height,
                )
            {
                continue;
            }
            // La direction du coup : de la boule vers le Robo, à plat ; ou d'un Robo à l'autre.
            let mut direction = if params.from_owner {
                other.center - robot.center
            } else {
                robot.center - ball.center
            };
            direction.y = Fx32::ZERO;
            let blow = Blow {
                kind,
                direction,
                attack: victims.attack,
                scale: damage_scale,
                class,
            };
            let mailbox = if bit == 1 {
                &mut *victims.foe
            } else {
                &mut *victims.own
            };
            mailbox.add(&blow, hit);
            ball.touched |= bit;
        }
        ball.age = ball.age.wrapping_add(1);
        if ball.age > grow + hold {
            ball.active = false;
        }
    }
    born
}
