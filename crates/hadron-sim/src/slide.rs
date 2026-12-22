//! Le glissement contre le décor : ce qu'`UpdateRobo` fait de la réponse du balayage, juste
//! après `IntegrateMotion` (`0x020F8BBC`–`0x020F93BC`, ov2) `[CRA][CONFIRMÉ EXP-018]`
//! (code lu ; pas relevés reproduits : `hadron-assets/tests/slide_trace.rs`).
//!
//! Image : le Robo est une balle posée à hauteur de hanches. On la pousse de l'ancienne à la
//! nouvelle position ; si un mur l'arrête, on la fait **glisser le long du mur** (tournée d'un
//! quart de tour, la normale du mur devient la direction du mur), puis on la pousse encore,
//! une fois, de ce glissement. Enfin l'élan perd ce qui rentre dans le mur.
//!
//! La hauteur, elle, ne change pas ici : le glissement est horizontal, la position garde la
//! hauteur donnée par `IntegrateMotion` (le suivi du sol vient après).

use hadron_fx::{Angle, Fx32, Vec3};

use crate::collision::CollisionWorld;

/// La bulle d'un Robo (`0x020E5160`). `[CRA][CONFIRMÉ EXP-018]`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bubble {
    /// Rayon : `fx32 [body + 0x234]` (`SP_07` : 15 974).
    pub radius: Fx32,
    /// Hauteur du centre au-dessus des pieds : `(s16 [body + 0x232] × [objet + 0x20]) >> 8`
    /// (`SP_07` : 30 473 ; l'origine de `[objet + 0x20]` est `[INCONNU]`, valeur relevée).
    pub lift: Fx32,
    /// `s16 [body + 0x232]` (8.8) : `GetBubble` le multiplie par `[objet + 0x14]` (la hauteur
    /// du bassin, `S + 0x318`) au lieu de `[objet + 0x20]` quand on lui passe « en l'air » (2),
    /// ce que seule l'IA fait (`AiArenaPointBlocked`) `[CRA][code lu]`.
    pub lift_factor: i16,
}

/// Au-delà de cet angle entre la normale du mur et l'élan (≈ 150°, presque de face), le
/// glissement contre le contour de l'arène ne garde que la part de l'élan le long du mur.
const HEAD_ON: u16 = 0x6B00;

/// Ce que le glissement rend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slid {
    /// La position corrigée (`S + 0x70`).
    pub position: Vec3,
    /// La normale du mur touché, nulle sans contact (`S + 0xAC`).
    pub wall: Vec3,
    /// La hauteur du centre de la bulle que le glissement laisse (`[sp + 0x200]`) : le haut
    /// du fil à plomb du suivi du sol part de là. Celle du départ, sauf arrêt par un mur :
    /// celle du centre corrigé par le premier balayage.
    pub probe_top: Fx32,
    /// L'objet touché par le dernier balayage qui a touché quelque chose (`None` : aucun).
    pub touched: Option<usize>,
    /// L'objet qui a **arrêté** la bulle au premier balayage (cas « arrêtée par un mur »,
    /// `0x020F8D00`) : `UpdateRobo` lit alors le drapeau `dmg` du bloc résultat (`0x020F8D74`)
    /// `[CRA][CONFIRMÉ EXP-036]` (relevé 24). `None` : rien touché, ou bulle repoussée (pas de
    /// lecture dans ce cas).
    pub stopped_by: Option<usize>,
    /// Le choc contre le contour de l'arène (EXP-046) : la place et la direction d'un
    /// `KABE_HIT` (appel 10 de `RoboEffectSpawn`, `0x020F9124`).
    ///
    /// Image : le Robo qui saute contre le mur invisible du bord y fait une onde, posée là où
    /// sa bulle s'arrête et tournée vers l'intérieur de l'arène.
    ///
    /// Détail `[CRA][code lu ; CONFIRMÉ EXP-046]` (scène `kabe`) : seulement **en l'air**
    /// (drapeau 2), bulle **arrêtée** au premier balayage (distance ≥ 0) par un objet du
    /// contour (`monde + 0x8800`) ; place = le centre corrigé de la bulle (`monde + 0x88AC`),
    /// direction = la normale couchée à plat (y = 0) puis remise à la longueur 1. La règle
    /// « un seul à la fois » est celle du carnet
    /// ([`RoboEffects::spawn_wall`](crate::effects::RoboEffects::spawn_wall)).
    pub wall_hit: Option<(Vec3, Vec3)>,
}

/// Le glissement d'un pas. `before` = la position avant `IntegrateMotion`, `after` = après ;
/// `velocity` = l'élan après `IntegrateMotion` (corrigé ici) ; `airborne` = drapeau 2.
pub fn slide(
    world: &CollisionWorld,
    before: Vec3,
    after: Vec3,
    velocity: &mut Vec3,
    airborne: bool,
    bubble: Bubble,
) -> Slid {
    let lift = Vec3::new(Fx32::ZERO, bubble.lift, Fx32::ZERO);
    let from = before + lift;
    // L'arrivée, remise à la hauteur du départ : balayage horizontal.
    let to = Vec3::new(after.x, from.y, after.z);
    let Some(hit) = world.sweep_sphere(from, to, bubble.radius) else {
        // Rien touché : la normale du mur est remise à zéro, l'élan ne change pas.
        return Slid {
            position: after,
            wall: Vec3::ZERO,
            probe_top: from.y,
            touched: None,
            stopped_by: None,
            wall_hit: None,
        };
    };

    let stopped_by = (hit.distance.raw() >= 0).then_some(hit.object);
    let wall_hit = stopped_by
        .filter(|&object| airborne && world.objects[object].is_area())
        .map(|_| (hit.center, flat_normal(hit.normal)));
    let (mut position, wall, probe_top, touched) = if hit.distance.raw() < 0 {
        // Repoussée : le centre corrigé, la normale telle quelle, sans glissement (relevé 7 :
        // mur, flanc et arête de la caisse, coin de l'arène).
        (hit.center, hit.normal, from.y, hit.object)
    } else {
        let (position, wall, touched) = stopped(world, hit, from, *velocity, airborne, bubble);
        (position, wall, hit.center.y, touched)
    };
    position.y = after.y;
    push_back(velocity, wall, airborne);
    Slid {
        position,
        wall,
        probe_top,
        touched: Some(touched),
        stopped_by,
        wall_hit,
    }
}

/// Une normale couchée à l'horizontale (y = 0), remise à la longueur 1 si elle n'est pas nulle
/// (`0x020F8D08`–`0x020F8D20`).
fn flat_normal(v: Vec3) -> Vec3 {
    let v = Vec3::new(v.x, Fx32::ZERO, v.z);
    if v.is_nonzero() { v.normalize() } else { v }
}

/// Arrêtée par un mur (`0x020F8D00`–`0x020F9294`) : glisser le long du mur, puis balayer une
/// seconde fois ce glissement. Rend la position (à hauteur de bulle), la normale du mur et
/// l'objet touché en dernier (celui du second balayage s'il touche, sinon le premier).
fn stopped(
    world: &CollisionWorld,
    hit: crate::collision::SweepHit,
    from: Vec3,
    velocity: Vec3,
    airborne: bool,
    bubble: Bubble,
) -> (Vec3, Vec3, usize) {
    // La normale du mur, couchée à l'horizontale.
    let flat = flat_normal;
    let normal = flat(hit.normal);
    let flat_velocity = Vec3::new(velocity.x, Fx32::ZERO, velocity.z);
    // La direction du mur : la normale tournée d'un quart de tour.
    let along = normal.rotate_y(Angle::QUARTER);
    // L'élan pris le long du mur, et sa direction (le signe de `along`).
    let part = along.dot(flat_velocity);
    let mut direction = along.scale(part);
    if part.raw() != 0 {
        direction = direction.normalize_or_up();
    }

    let position = hit.center;
    let keeps_speed =
        world.objects[hit.object].is_area() && !airborne && glancing(normal, flat_velocity);
    let distance = if keeps_speed {
        // Contour de l'arène, de biais : on garde toute la vitesse, moins le chemin déjà
        // fait jusqu'au mur.
        flat_velocity.length() - (position - from).length()
    } else {
        // Sinon : seulement la part de l'élan le long du mur.
        part.wrapping_abs()
    };
    let slid = Vec3::mul_add(distance, direction, position);

    // Second balayage, du point d'arrêt au point glissé.
    match world.sweep_sphere(position, slid, bubble.radius) {
        Some(again) => (again.center, flat(again.normal), again.object),
        None => (slid, normal, hit.object),
    }
}

/// L'élan rencontre-t-il le mur de biais (angle avec la normale < `0x6B00`) plutôt que de
/// face ? Sans élan, la direction prise est l'opposé de la normale (donc « de face »).
fn glancing(normal: Vec3, flat_velocity: Vec3) -> bool {
    let heading = if flat_velocity.is_nonzero() {
        flat_velocity.normalize()
    } else {
        normal.scale(-Fx32::ONE)
    };
    Angle::acos(normal.dot(heading)).raw() < HEAD_ON
}

/// L'élan perd ce qui rentre dans le mur (`0x020F9298`–`0x020F93AC`). Au sol : exactement
/// cette part. En l'air : 1,5 fois cette part (un petit rebond), en gardant la hauteur de
/// l'élan si le mur regarde vers le haut (ou à l'horizontale).
fn push_back(velocity: &mut Vec3, wall: Vec3, airborne: bool) {
    let into = velocity.dot(wall);
    if into.raw() >= 0 {
        return;
    }
    if !airborne {
        *velocity = Vec3::mul_add(-into, wall, *velocity);
        return;
    }
    // `(−into × 1,5 + 0x800) >> 12`, sur 64 bits, bas 32 bits.
    let bounce = Fx32::from_raw((((-into).raw() as i64 * 0x1800 + 0x800) >> 12) as i32);
    let keep_height = wall.y.raw() >= 0;
    let height = velocity.y;
    *velocity = Vec3::mul_add(bounce, wall, *velocity);
    if keep_height {
        velocity.y = height;
    }
}
