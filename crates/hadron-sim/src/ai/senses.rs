//! Les mesures du cerveau (Phase 10, sous-étape 10.4, palier 4) : ce qu'il lit du monde au
//! début de chaque tour de combat, **sans tirage**, avant ses décisions.
//!
//! Image : avant de choisir quoi faire, le joueur invisible jette un coup d'œil à l'écran :
//! « il est loin ? je le vois ? si je lâche la croix, où est-ce que je m'arrête ? ». Ces
//! réponses sont rangées dans son cerveau (`AiBrain`), puis ses décisions les lisent.
//!
//! En vrai : la première partie du cas 3 d'`AiBrainThinkStep` (`0x021091BC`), pour le Robo qui
//! pense (le n° 1), jusqu'à la situation de Fusion. Les mesures partent du **centre du corps**
//! des Robos (`S + 0x308`) et de leur état, tels que la fin du pas précédent les a laissés : le
//! cerveau pense avant les pas du tour (EXP-061). La classe du mouvement de l'autre garde une
//! mémoire d'un tour à l'autre : [`Senses`] est gardé dans le cerveau.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::charge::ChargeParams;
use crate::collision::CollisionWorld;
use crate::walk::{AirdashParams, Mover};

/// Le point où le cerveau cherche un sol qui blesse : 5,0 devant le centre, le long de la
/// direction de marche (`0x02109300`).
const AHEAD: Fx32 = Fx32::from_raw(0x5000);
/// La longueur du rayon vertical qui cherche ce sol : 50,0 vers le bas (`AiDamageFloorBelow`,
/// `0x0210761C`).
const FLOOR_PROBE: Fx32 = Fx32::from_raw(0x32000);
/// Le rayon vertical sous le bout d'un airdash : 100,0 vers le bas (`AiAirdashLandsOnDamage`,
/// `0x02107558`).
const AIRDASH_PROBE: Fx32 = Fx32::from_raw(0x64000);
/// Les 8 directions de la croix, avant d'être tournées par l'angle de la caméra
/// (`AiMarkDamageAirdashDirs`, `0x021072D8`), en unités de 1,0 : haut (−z, comme la croix à
/// l'angle 0, [`crate::direction::PAD_ANGLES`]), haut-droite, droite (+x), bas-droite, bas,
/// bas-gauche, gauche, haut-gauche.
const AIRDASH_DIRS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// Le cosinus de 45° (`0xB50`) : au-delà, l'élan de l'autre va « vers nous ou en s'éloignant ».
const COS_45: i32 = 0xB50;
/// Une classe 1 ou 2 qui succède à l'autre n'est retenue qu'à sa 5ᵉ répétition (`0x02109384`).
const MOTION_REPEATS: i32 = 5;

/// Ce que le cerveau mesure à chaque tour de combat (champs d'`AiBrain`), gardé d'un tour à
/// l'autre (tout à 0 à la création du cerveau, `AiBrainsCreate`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Senses {
    /// `+0x08` : 1 si l'autre est en Fusion pure ou si sa classe vaut 5, 2 si c'est le Robo
    /// lui-même qui est en Fusion pure, 0 sinon (`0x02109404`).
    pub soul_situation: i32,
    /// `+0x0C` : la classe du mouvement de l'autre ([`classify`]), retenue avec hystérésis.
    pub foe_motion: i32,
    /// `+0x10` : sa durée (le décompte de l'autre), ou les répétitions d'une classe 1 ou 2.
    pub foe_motion_count: i32,
    /// `+0x14` : où le Robo s'arrêterait s'il freinait maintenant ([`stop_point`]).
    pub stop_point: Vec3,
    /// `+0x20` : le Robo est en l'air (`S + 1` = 2, `RoboIsAirborne`).
    pub airborne: bool,
    /// `+0x24` : un sol qui blesse 5,0 devant lui ([`damage_floor_ahead`]).
    pub damage_floor_ahead: bool,
    /// `+0x28` : la distance à plat (hauteurs ignorées) entre les deux centres
    /// (`AiMeasureFoeDistance`, `0x021079EC` : `VEC_Distance`).
    pub foe_flat_distance: Fx32,
    /// `+0x2C` : le rayon du centre du Robo à celui de l'autre ne touche rien
    /// (`AiCheckFoeLineOfSight`, `0x02107980` : `CastRay` rend 3).
    pub foe_in_sight: bool,
    /// `+0x34` à `+0x50` : pour chacune des 8 directions de la croix, un airdash dans cette
    /// direction finirait au-dessus d'un sol qui blesse ([`airdash_dirs_damage`]).
    pub airdash_dirs_damage: [bool; 8],
}

/// Le Robo qui pense, tel que le cerveau le lit au début du tour.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    /// Son pas précédent : place, vitesse et direction de marche, drapeau, poussée du sol.
    pub mover: &'a Mover,
    /// Le centre de son corps (`S + 0x308`).
    pub center: Vec3,
    /// Son accélération au sol (`S + 0x3A00`).
    pub accel: Fx32,
    /// `body + 0x1FA` = 1 : il ne craint pas les sols qui blessent.
    pub steady: bool,
    /// Il est en Fusion pure (sa jauge à l'état 3).
    pub boosted: bool,
    /// Son airdash, tel que sa saleté l'a laissé (vitesse `S + 0x3A24`, pas `S + 0x3A20`).
    pub airdash: &'a AirdashParams,
    /// L'angle avec lequel sa croix est lue (`Camera + 0x72`).
    pub camera: Angle,
}

/// L'autre Robo, tel que le cerveau le lit au début du tour.
#[derive(Clone, Copy, Debug)]
pub struct Other<'a> {
    /// Son pas précédent : place, élan, drapeau, décompte (`S + 0x24`), attaque chargée, DOWN.
    pub mover: &'a Mover,
    /// Le centre de son corps (`S + 0x308`).
    pub center: Vec3,
    /// Ses pas d'invulnérabilité restants (`s8 S + 9`).
    pub guard: i8,
    /// Il est en Fusion pure (sa jauge à l'état 3).
    pub boosted: bool,
    /// Le bloc de son attaque chargée (fiche du corps + 0x250), s'il en a une.
    pub charge: Option<&'a ChargeParams>,
    /// Ses boutons du pas d'avant (`S + 0x20`), son accélération et sa vitesse maximale au sol :
    /// la prédiction de sa place après n pas (`AiPredictGroundPosition`, la bombe de l'IA).
    pub held: crate::Buttons,
    pub accel: Fx32,
    pub max_speed: Fx32,
    /// Son seau d'usure (`s16 S + 0x28`) et sa taille (`body + 0x184`) : l'airdash d'attaque
    /// en mode 1 n'est lancé que si un coup ferait déborder le seau.
    pub wear: i16,
    pub endurance: i16,
}

impl Senses {
    /// Les mesures du Robo `me` face à `other`, dans l'ordre du jeu `[CRA][code lu]` (comparées
    /// au cerveau relevé : EXP-062). Rend `true` si la classe de l'autre ou « en l'air » a
    /// changé : le jeu relance alors `AiClampActionDelays`, qui remet aussi à 0 les délais des
    /// examens des menaces ([`crate::ai::threats::Threats`]) `[CRA][CONFIRMÉ EXP-062]`.
    pub fn sense(&mut self, me: Body, other: Other, world: &CollisionWorld) -> bool {
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        self.foe_flat_distance = flat(me.center).distance(flat(other.center));
        self.foe_in_sight = world.cast_ray(me.center, other.center).is_none();
        self.stop_point = stop_point(me);
        self.damage_floor_ahead = damage_floor_ahead(me, world);
        self.airdash_dirs_damage = airdash_dirs_damage(me, world);
        // La classe du mouvement de l'autre (`0x02109340`–`0x02109400`) : une classe 1 qui suit
        // une classe 2 (ou l'inverse) compte ses répétitions et ne remplace l'ancienne qu'à la
        // 5ᵉ ; les autres classes rangent leur durée.
        let airborne = me.mover.walker.flag == 2;
        let (mut class, count) = classify(me.mover, &other);
        match class {
            1 | 2 if self.foe_motion == 3 - class => {
                self.foe_motion_count += 1;
                if self.foe_motion_count < MOTION_REPEATS {
                    class = self.foe_motion;
                }
            }
            1 | 2 => {}
            _ => self.foe_motion_count = count,
        }
        // Un changement (en l'air, ou de classe) remet le compteur à la durée.
        // `AiClampActionDelays` suit, dans `Brain::fight` (`combat::Combat::clamp_delays`).
        let changed = self.airborne != airborne || self.foe_motion != class;
        if changed {
            self.airborne = airborne;
            self.foe_motion = class;
            self.foe_motion_count = count;
        }
        // La situation de Fusion (`0x02109404`–`0x02109430`).
        // Son changement annule aussi la manœuvre 1 (`Brain::fight`).
        self.soul_situation = if self.foe_motion == 5 || other.boosted {
            1
        } else if me.boosted {
            2
        } else {
            0
        };
        changed
    }
}

/// La classe du mouvement de l'autre et sa durée (`AiClassifyFoeMotion`, `0x0210775C`)
/// `[CRA][code lu]` : 5 s'il est intouchable (durée : ses pas d'invulnérabilité) ou dans son
/// attaque chargée ; 4 s'il est à terre (5 sous 11 pas restants) ; 3 au sol pendant un décompte
/// (reprise, tir…) ; 0 au sol sans élan ; sinon, selon l'angle entre son élan à plat et la
/// direction de nous à lui : 2 à moins de 45° (vers nous ou en s'éloignant), 1 de côté.
fn classify(me: &Mover, other: &Other) -> (i32, i32) {
    let o = other.mover;
    let left = i32::from(o.countdown());
    if other.guard >= 1 {
        return (5, i32::from(other.guard));
    }
    if let Some(charge) = o.charging {
        let Some(params) = other.charge else {
            return (0, 0);
        };
        // Bloc `+0x20` bit 2, `+0x3E`, `+0x40` : la fiche du corps `+0x270`, `+0x28E`, `+0x290`.
        let third = params.flags & 4 != 0;
        let tail = |n: i32| {
            if third {
                n + i32::from(params.phase_steps[2])
            } else {
                n
            }
        };
        return match charge.phase {
            0 => (5, tail(left + i32::from(params.phase_steps[1]))),
            1 => (5, tail(left)),
            2 => (if third { 5 } else { 3 }, left),
            _ => (0, 0),
        };
    }
    if o.down_flag {
        return (if left < 11 { 5 } else { 4 }, left);
    }
    if o.walker.flag != 2 {
        if left > 0 {
            return (3, left);
        }
        if !o.walker.velocity.is_nonzero() {
            return (0, 0);
        }
    }
    // `VEC_NormalizeOrKeep` rend 0 pour un vecteur nul.
    let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
    let to_other = flat(o.walker.position - me.walker.position);
    if !to_other.is_nonzero() {
        return (1, 0);
    }
    let motion = flat(o.walker.velocity);
    if !motion.is_nonzero() {
        return (2, 0);
    }
    let cos = to_other.normalize().dot(motion.normalize()).raw();
    (
        if (-COS_45..=COS_45).contains(&cos) {
            1
        } else {
            2
        },
        0,
    )
}

/// Le point d'arrêt prévu (`AiPredictGroundPosition`, `0x02107698`, avec 0 pas) : tant que la
/// vitesse au sol est positive, on l'ajoute au chemin et on compte un pas, puis on lui retire
/// l'accélération ; le point = centre + chemin × direction de marche + pas × poussée du sol
/// (`VEC_MultAdd`, produits tronqués).
fn stop_point(me: Body) -> Vec3 {
    let none = crate::Buttons::NONE;
    predict_ground(me.mover, me.center, me.accel, Fx32::ZERO, none, 0)
}

/// `AiPredictGroundPosition` (`0x02107698`) : la place du Robo après `steps` pas. Avec 0 pas,
/// son point d'arrêt (ci-dessus). Avec n pas : à chaque pas, la vitesse au sol monte de
/// l'accélération (jusqu'à la vitesse maximale) si la croix était tenue au pas d'avant
/// (`S + 0x20 & 0xF0`), sinon elle en descend (jusqu'à 0), et s'ajoute au chemin ; le point =
/// centre + chemin × direction de marche + pas × poussée du sol (produits tronqués).
pub(super) fn predict_ground(
    mover: &Mover,
    center: Vec3,
    accel: Fx32,
    max_speed: Fx32,
    held: crate::Buttons,
    steps: i32,
) -> Vec3 {
    let walker = &mover.walker;
    let (mut speed, mut path, mut count) = (walker.speed.raw(), 0i32, 0i32);
    let accel = accel.raw();
    if steps == 0 {
        // Le jeu boucle sans fin si l'accélération n'est pas positive ; aucun Robo n'est ainsi.
        while speed > 0 && accel > 0 {
            path = path.wrapping_add(speed);
            count = count.wrapping_add(0x1000);
            speed -= accel;
        }
    } else {
        let walking = held.bits() & 0xF0 != 0;
        for _ in 0..steps {
            speed = if walking {
                speed.wrapping_add(accel).min(max_speed.raw())
            } else {
                speed.wrapping_sub(accel).max(0)
            };
            path = path.wrapping_add(speed);
        }
        count = steps.max(0).wrapping_shl(12);
    }
    let point = Vec3::mul_add(Fx32::from_raw(path), walker.direction, center);
    Vec3::mul_add(Fx32::from_raw(count), mover.surface.push, point)
}

/// Un sol qui blesse devant (`0x021092F0`–`0x02109324`, `AiDamageFloorBelow`) : un rayon de
/// 50,0 vers le bas depuis 5,0 devant le centre ; vrai s'il touche un objet `msh_dmg`, sauf
/// pour un corps qui ne les craint pas (`body + 0x1FA` = 1). Le jeu lit le drapeau `dmg` du bloc
/// de résultats (commun à tous les rayons) seulement si ce rayon a touché quelque chose
/// (`monde + 0x87FC` : l'objet touché, 0 sinon) `[CRA][CONFIRMÉ EXP-062]` (`stage015` : 25 tours
/// à 1, identiques au jeu).
fn damage_floor_ahead(me: Body, world: &CollisionWorld) -> bool {
    let ahead = me.center + me.mover.walker.direction.scale(AHEAD);
    damage_floor_below(world, ahead, me.steady)
}

/// `AiDamageFloorBelow` (`0x0210761C`) : un rayon de 50,0 vers le bas depuis `point` touche-t-il
/// un objet `msh_dmg` ? Jamais pour un corps qui ne les craint pas.
pub(super) fn damage_floor_below(world: &CollisionWorld, point: Vec3, steady: bool) -> bool {
    if steady {
        return false;
    }
    let below = point - Vec3::new(Fx32::ZERO, FLOOR_PROBE, Fx32::ZERO);
    world
        .cast_ray(point, below)
        .is_some_and(|hit| world.objects[hit.object].is_dmg())
}

/// Les directions d'airdash dangereuses (`AiMarkDamageAirdashDirs`, `0x021072D8`)
/// `[CRA][code lu]` : chaque direction de la croix est tournée par l'angle de la caméra
/// (`MTX_RotY33`, `MTX_MultVec33` : exact pour ces vecteurs de 0 et ±1,0), puis normalisée ;
/// le bout de l'airdash = centre + direction × (vitesse × pas : produit entier) ; un rayon de
/// 100,0 vers le bas depuis ce bout touche-t-il un objet `msh_dmg` ? Contrairement au sol
/// devant ([`damage_floor_ahead`]), le corps qui ne craint pas ces sols n'y change rien.
fn airdash_dirs_damage(me: Body, world: &CollisionWorld) -> [bool; 8] {
    let reach = Fx32::from_raw(
        me.airdash
            .dash_speed
            .raw()
            .wrapping_mul(i32::from(me.airdash.dash_steps as i16)),
    );
    AIRDASH_DIRS.map(|(x, z)| {
        let unit = |n: i32| Fx32::from_raw(n * 0x1000);
        let dir = Vec3::new(unit(x), Fx32::ZERO, unit(z))
            .rotate_y(me.camera)
            .normalize();
        let end = Vec3::mul_add(reach, dir, me.center);
        let below = end - Vec3::new(Fx32::ZERO, AIRDASH_PROBE, Fx32::ZERO);
        world
            .cast_ray(end, below)
            .is_some_and(|hit| world.objects[hit.object].is_dmg())
    })
}
