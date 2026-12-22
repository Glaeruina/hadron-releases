//! Les repères de l'IA (Phase 10, sous-étape 10.4, palier 4c) : une vingtaine de points de
//! l'arène où le cerveau peut aller ou fuir.
//!
//! Image : des plots posés sur le sol de l'arène. Chaque fois que l'arène est dessinée, on
//! reprend **un** plot, à tour de rôle : on le remet à sa place de la fiche (en le faisant suivre
//! la plateforme qui le porte, s'il y en a une), puis on le laisse tomber sur le sol.
//!
//! En vrai : la fiche `perform/stage` donne leur nombre (`+0x1E4`), l'os de collision qui porte
//! chacun (`+0x1E8`) et leur place de base (`+0x208`) ; l'arène tient leurs places à jour
//! (`arène + 0x5B0`) et le prochain rafraîchi (`arène + 0x1830`), dans `DrawArena`
//! (`0x02025DF4`, main) `[CRA][code lu]`.

use hadron_fx::{Fx32, Vec3};

use crate::Rand;
use crate::ai::Profile;
use crate::collision::{CollisionWorld, spheres_meet};
use crate::gun::Shooter;

/// La demi-longueur du rayon vertical qui pose un repère sur le sol : 30,0 au-dessus et
/// au-dessous de sa place.
const DROP: Fx32 = Fx32::from_raw(0x1E000);
/// Le nombre de cases des tableaux du cerveau, un par repère possible.
pub const MAX_WAYPOINTS: usize = 32;
/// Un repère d'évasion s'écarte de plus d'environ 35° de la direction de l'autre
/// (cos 35° ≈ `0xD1B`, `AiFindNearAndEscapeWaypoints`).
const ESCAPE_COS: i32 = 0xD1B;
/// Plus près que 20,0 (`0x14001` exclu), l'autre est « sur le chemin » s'il est à moins
/// d'environ 80° de la direction du repère (cos 80° ≈ `0x2C7`).
const NEAR: i32 = 0x14001;
const PATH_COS: i32 = 0x2C7;
/// Plus loin : le chemin vers le repère passe-t-il dans la boule de l'autre ? Deux boules de
/// rayon 10,0 (`SpheresMeet`).
const PATH_RADIUS: Fx32 = Fx32::from_raw(0xA000);
/// La note d'un repère va de 1 à 100 ; la rampe monte jusqu'à 100,0.
const TOP_SCORE: i32 = 100;
/// Un tir qui toucherait en plus de 30 pas compte pour 30.
const MAX_SHOT_STEPS: i32 = 30;

/// Les repères d'une arène.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waypoints {
    /// La place de base de chaque repère (fiche `+0x208`).
    pub base: Vec<Vec3>,
    /// L'objet de collision qui porte chacun (fiche `+0x1E8` : un os du **décor dessiné**,
    /// relié par son nom à l'objet de collision, `CollisionLinkBonesByName`) ; `None` : aucun
    /// `[CRA][code lu ; CONFIRMÉ EXP-062]` (`stage044` : l'os 2 du décor est `msh_obj1`, l'objet
    /// 2 des collisions, et non l'objet dont l'os des collisions vaut 2).
    pub objects: Vec<Option<usize>>,
    /// Les places tenues à jour (`arène + 0x5B0`) : au premier tour du combat, les places de
    /// base, pas encore posées sur le sol ; le dessin de la fin de ce tour pose le repère 0, le
    /// suivant le 1, etc. `[CRA][CONFIRMÉ EXP-062]` (cerveau relevé : le repère 9 à y = 0
    /// pendant 10 tours, le 17 pendant 18, puis à 0,1). Qui les recopie de la fiche :
    /// `[INCONNU]`.
    pub points: Vec<Vec3>,
    /// Le prochain repère rafraîchi (`arène + 0x1830`).
    pub next: usize,
    /// Les liaisons permises par la fiche (`+0x388`, ligne = repère de départ) : on peut aller
    /// du repère `i` au repère `j`.
    pub allowed: [[bool; MAX_WAYPOINTS]; MAX_WAYPOINTS],
    /// Les liaisons libres (`arène + 0x1834`, `AiArenaCheckWaypointLinks`) : permises, et sans
    /// décor entre les deux repères ; une ligne refaite par examen ([`Waypoints::check_links`]).
    /// Vides ici au départ ; le contenu de départ de l'arène ne compte pas : la navigation attend
    /// que tous les repères aient été examinés (`+0x74`), chaque ligne est donc refaite avant.
    pub links: [[bool; MAX_WAYPOINTS]; MAX_WAYPOINTS],
    /// Les coupes de liaisons selon l'image du décor animé ([`DECOR_CUTS_1`] pour `stage027`,
    /// [`DECOR_CUTS_2`] pour `stage035`) ; vide dans les autres arènes.
    pub decor_cuts: &'static [DecorCut],
}

/// Des liaisons coupées tant que l'image du squelette du décor est dans une des plages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecorCut {
    /// Les plages d'images (bornes comprises).
    pub frames: &'static [(u16, u16)],
    /// Les liaisons coupées, `i × 32 + j` (du repère `i` au repère `j`).
    pub links: &'static [u16],
}

/// `stage027` (`arène + 4` = 1, `AiCutWaypointLinksDecor1`, `0x02107D54`) : des passages que
/// le décor ferme à certaines images `[CRA][code lu]` (genre choisi par le nom de l'arène,
/// `0x02026FF0`).
pub const DECOR_CUTS_1: &[DecorCut] = &[
    DecorCut {
        frames: &[(0xB4, 0x184)],
        links: &[0x1AE, 0x1CD],
    },
    DecorCut {
        frames: &[(0x23B, 0x309)],
        links: &[0x46, 0xA6, 0x146],
    },
    DecorCut {
        frames: &[(0x3C1, 0x48F)],
        links: &[0xEF, 0x1E7],
    },
    DecorCut {
        frames: &[(0x547, 0x641), (0xA09, 0xB00)],
        links: &[
            0x24, 0x46, 0x85, 0xA9, 0xC5, 0xCA, 0xE8, 0x109, 0x16A, 0x18B, 0x1A8, 0x1AE, 0x1CB,
            0x1CD, 0x20D, 0x22E,
        ],
    },
    DecorCut {
        frames: &[(0x701, 0x7C7)],
        links: &[0x20, 0xE0, 0x192, 0x24C],
    },
    DecorCut {
        frames: &[(0x883, 0x949)],
        links: &[0x1D1, 0x211, 0x251],
    },
    DecorCut {
        frames: &[(0xBBC, 0xC7E)],
        links: &[0x10D, 0x1A8, 0x43, 0x183],
    },
    DecorCut {
        frames: &[(0xD42, 0xE0C)],
        links: &[0x24, 0xA4, 0x1B0, 0x1F0, 0x230],
    },
];

/// `stage035` (`arène + 4` = 2, `AiCutWaypointLinksDecor2`, `0x02107AE0`) `[CRA][code lu]`.
pub const DECOR_CUTS_2: &[DecorCut] = &[
    DecorCut {
        frames: &[
            (0x59, 0x14D),
            (0x366, 0x474),
            (0x50A, 0x5FE),
            (0x815, 0x925),
            (0x9B9, 0xAAD),
            (0xCC6, 0xDD4),
        ],
        links: &[0x01, 0x20, 0x211, 0x230],
    },
    DecorCut {
        frames: &[
            (0xED, 0x1E1),
            (0x2CD, 0x493),
            (0x59E, 0x695),
            (0x77E, 0x942),
            (0xA50, 0xB41),
            (0xC30, 0xDF1),
        ],
        links: &[0x02, 0x40, 0x66, 0xC3, 0x16E, 0x1CB, 0x1F1, 0x22F],
    },
    DecorCut {
        frames: &[
            (0x186, 0x277),
            (0x2CD, 0x4B0),
            (0x635, 0x72E),
            (0x77E, 0x964),
            (0xAE6, 0xBD5),
            (0xC30, 0xE0F),
        ],
        links: &[0x25, 0xA1, 0x87, 0xE4, 0x14D, 0x1AA, 0x190, 0x20C],
    },
];

impl Waypoints {
    /// Les repères d'une fiche : places de base et objets porteurs, un par repère.
    pub fn new(base: Vec<Vec3>, objects: Vec<Option<usize>>) -> Self {
        let points = base.clone();
        Self {
            base,
            objects,
            points,
            next: 0,
            allowed: [[false; MAX_WAYPOINTS]; MAX_WAYPOINTS],
            links: [[false; MAX_WAYPOINTS]; MAX_WAYPOINTS],
            decor_cuts: &[],
        }
    }

    /// Les mêmes repères, avec les liaisons permises par la fiche.
    pub fn with_allowed(mut self, allowed: [[bool; MAX_WAYPOINTS]; MAX_WAYPOINTS]) -> Self {
        self.allowed = allowed;
        self
    }

    pub fn with_decor_cuts(mut self, cuts: &'static [DecorCut]) -> Self {
        self.decor_cuts = cuts;
        self
    }

    /// `AiCutWaypointLinksByDecorFrame` (`0x02107F2C`), juste après [`Waypoints::check_links`] :
    /// à l'image `frame` du squelette du décor, les liaisons des plages qui la contiennent sont
    /// coupées, dans tout le tableau ; elles le restent jusqu'à ce que leur ligne soit refaite.
    pub fn cut_by_decor(&mut self, frame: u16) {
        for cut in self.decor_cuts {
            if cut.frames.iter().any(|&(a, b)| (a..=b).contains(&frame)) {
                for &link in cut.links {
                    let (i, j) = (
                        usize::from(link) / MAX_WAYPOINTS,
                        usize::from(link) % MAX_WAYPOINTS,
                    );
                    self.links[i][j] = false;
                }
            }
        }
    }

    /// `AiArenaCheckWaypointLinks` (`0x02107F90`), au début de l'examen du repère `i` par un
    /// cerveau (`AiScanWaypointStep`, pour chacun des deux Robos, le nôtre d'abord) : la ligne
    /// `i` refaite. Une liaison permise est libre si un rayon du repère `i` au repère `j`, chacun
    /// monté du bas de la bulle de **ce** Robo (`j` pas plus bas que `i`), ne touche rien.
    ///
    /// Les coupes selon l'image du décor animé : [`Waypoints::cut_by_decor`].
    pub fn check_links(&mut self, i: usize, bubble_bottom: Fx32, world: &CollisionWorld) {
        if self.is_empty() {
            return;
        }
        let i = i.min(self.len() - 1);
        let lift = |p: Vec3| Vec3::new(p.x, p.y + bubble_bottom, p.z);
        let from = lift(self.points[i]);
        for j in 0..self.len().min(MAX_WAYPOINTS) {
            let to = lift(self.points[j]);
            let to = Vec3::new(to.x, to.y.max(from.y), to.z);
            self.links[i][j] = self.allowed[i][j] && world.cast_ray(from, to).is_none();
        }
    }

    /// Le nombre de repères (fiche `+0x1E4`).
    pub fn len(&self) -> usize {
        self.base.len()
    }

    /// Aucun repère (l'IA ne les examine pas).
    pub fn is_empty(&self) -> bool {
        self.base.is_empty()
    }

    /// Un dessin de l'arène (`DrawArena`, `0x02025F70`–`0x02026050`) : le repère `next`
    /// reprend sa place de base, passée par la matrice de l'objet qui le porte s'il y en a un
    /// (`MTX_MultVec43`) ; un rayon de 30,0 au-dessus à 30,0 au-dessous le pose sur ce qu'il
    /// touche (point reculé de 0,1) ; puis `next` avance, et revient à 0 au bout.
    pub fn refresh(&mut self, world: &CollisionWorld) {
        if self.is_empty() {
            return;
        }
        if self.next >= self.len() {
            self.next = 0;
        }
        let i = self.next;
        let mut point = self.base[i];
        if let Some(object) = self.objects[i].and_then(|o| world.objects.get(o)) {
            point = object.to_world(point);
        }
        let lift = Vec3::new(Fx32::ZERO, DROP, Fx32::ZERO);
        if let Some(hit) = world.cast_ray(point + lift, point - lift) {
            point = hit.point;
        }
        self.points[i] = point;
        self.next += 1;
    }
}

/// Ce que le cerveau d'un Robo sait des repères (champs d'`AiBrain`), gardé d'un tour à
/// l'autre (tout à 0 à la création du cerveau).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Survey {
    /// `+0x70` : le repère examiné à ce tour ; `+0x74` : tous l'ont été au moins une fois.
    pub scan: usize,
    pub scan_done: bool,
    /// `+0x78 + 4i` : la distance à plat du Robo à chaque repère.
    pub distances: [Fx32; MAX_WAYPOINTS],
    /// `+0xF8 + 4i` : le rayon du Robo vers le repère touche le décor.
    pub blocked: [bool; MAX_WAYPOINTS],
    /// `+0x178 + 4i` : l'autre Robo est sur le chemin (cerveau doté d'une fiche seulement).
    pub foe_on_path: [bool; MAX_WAYPOINTS],
    /// `+0x1F8`, `+0x1FC` : le repère libre le plus proche et sa place.
    pub nearest: i32,
    pub nearest_point: Vec3,
    /// `+0x208`, `+0x20C` : le repère d'évasion et sa place (cerveau doté d'une fiche).
    pub escape: i32,
    pub escape_point: Vec3,
    /// `+0x218 + 4i` : en combien de pas une balle de l'autre, déjà en vol, toucherait le
    /// Robo posé sur le repère (−1 : elles le manqueraient ; −2 : aucune balle en vol).
    pub bullet_steps: [i32; MAX_WAYPOINTS],
    /// `+0x298 + 0x80m + 4i` : la note de 1 à 100 du repère `i` pour le mode `m`.
    pub scores: [[i32; MAX_WAYPOINTS]; 3],
}

/// Les valeurs de départ, posées par `AiBrainsCreate` (`0x02104C30`) `[CRA][code lu ; CONFIRMÉ
/// EXP-062]` (premier tour relevé : les repères pas encore examinés à −1 et 100).
impl Default for Survey {
    fn default() -> Self {
        Self {
            scan: 0,
            scan_done: false,
            distances: [Fx32::ZERO; MAX_WAYPOINTS],
            blocked: [false; MAX_WAYPOINTS],
            foe_on_path: [false; MAX_WAYPOINTS],
            nearest: -1,
            nearest_point: Vec3::ZERO,
            escape: -1,
            escape_point: Vec3::ZERO,
            bullet_steps: [-1; MAX_WAYPOINTS],
            scores: [[TOP_SCORE; MAX_WAYPOINTS]; 3],
        }
    }
}

/// Ce que le cerveau doté d'une fiche lit de plus pour noter le repère examiné.
#[derive(Debug)]
pub struct Scoring<'a> {
    /// Les notes de sa fiche.
    pub profile: &'a Profile,
    /// Le relevé de l'autre cerveau, fait juste avant au même tour : la distance de l'autre
    /// Robo à chaque repère et son rayon vers lui.
    pub other: &'a Survey,
    /// La hauteur du bassin du Robo qui pense (`S + 0x318`, `RoboBodyGetRootY`) : le repère
    /// est visé à cette hauteur.
    pub root_height: Fx32,
    /// Le rayon de sa sphère de touche (`body + 0x23C`).
    pub radius: Fx32,
    /// L'autre Robo et son pistolet.
    pub shooter: Shooter<'a>,
    /// Le générateur : la dispersion des balles en vol y tire.
    pub rand: &'a mut Rand,
}

/// Le Robo dont le cerveau relève les repères, au début du tour.
#[derive(Clone, Copy, Debug)]
pub struct Surveyor {
    /// Sa position (`S + 0x70`).
    pub position: Vec3,
    /// La hauteur du bas de sa bulle au-dessus de ses pieds (`RoboBubbleBottomHeight`,
    /// `0x020E513C` : hauteur du centre de la bulle moins son rayon).
    pub bubble_bottom: Fx32,
    /// La position de l'autre Robo (`[S + 0x100]`… `S₂ + 0x70`).
    pub other: Vec3,
    /// Le cerveau a une fiche `perform/commander` : il pense (le Robo 1), et relève aussi
    /// l'évasion et l'autre sur le chemin.
    pub thinks: bool,
}

impl Survey {
    /// Un tour du cerveau sur les repères (`AiBrainsStep`, `0x02109618`), fait pour chaque
    /// Robo à chaque tour, qu'il soit dans son dé ou non : le plus proche et l'évasion
    /// ([`Survey::find`]), puis l'examen d'un repère ([`Survey::scan_one`]).
    pub fn step(
        &mut self,
        me: Surveyor,
        points: &[Vec3],
        world: &CollisionWorld,
        scoring: Option<Scoring>,
    ) {
        self.find(me, points);
        self.scan_one(me, points, world, scoring);
    }

    /// `AiFindNearAndEscapeWaypoints` (`0x02108440`) `[CRA][code lu]` : les distances à plat ;
    /// le plus proche des repères ni bloqués ni gênés ; le plus loin de ceux qui s'écartent
    /// de plus de 35° de la direction de l'autre. Sans candidat, l'ancien reste.
    fn find(&mut self, me: Surveyor, points: &[Vec3]) {
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let here = flat(me.position);
        let to_other = flat(me.other) - here;
        let (mut nearest, mut best) = (None, i32::MAX);
        let (mut escape, mut far) = (None, i32::MIN);
        for (i, &point) in points.iter().enumerate().take(MAX_WAYPOINTS) {
            let there = flat(point);
            let distance = here.distance(there).raw();
            self.distances[i] = Fx32::from_raw(distance);
            if !self.blocked[i] && !self.foe_on_path[i] && distance < best {
                (nearest, best) = (Some(i), distance);
            }
            let to_point = there - here;
            if me.thinks
                && to_point.is_nonzero()
                && to_other.is_nonzero()
                && to_point.normalize().dot(to_other.normalize()).raw() < ESCAPE_COS
                && far < distance
            {
                (escape, far) = (Some(i), distance);
            }
        }
        if let Some(i) = nearest {
            (self.nearest, self.nearest_point) = (i as i32, points[i]);
        }
        if let Some(i) = escape {
            (self.escape, self.escape_point) = (i as i32, points[i]);
        }
    }

    /// `AiScanWaypointStep` (`0x02108094`) `[CRA][code lu]`, le repère `scan` : un rayon du bas
    /// de la bulle du Robo vers le même point au-dessus du repère (pas plus bas que le départ) ;
    /// l'autre sur le chemin (près : l'angle ; loin : deux boules de 10,0) ; puis le suivant.
    ///
    /// Avec une fiche ([`Scoring`]), les trois notes du repère et les balles en vol.
    /// Les liaisons de l'arène sont refaites à part, avant : [`Waypoints::check_links`].
    fn scan_one(
        &mut self,
        me: Surveyor,
        points: &[Vec3],
        world: &CollisionWorld,
        scoring: Option<Scoring>,
    ) {
        if points.is_empty() {
            return;
        }
        let i = self.scan.min(points.len() - 1);
        let lift = Vec3::new(Fx32::ZERO, me.bubble_bottom, Fx32::ZERO);
        let from = me.position + lift;
        let point = points[i];
        let to = Vec3::new(point.x, (point.y + me.bubble_bottom).max(from.y), point.z);
        self.blocked[i] = world.cast_ray(from, to).is_some();
        if me.thinks {
            let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
            let (start, end, other) = (flat(from), flat(to), flat(me.other));
            let path = end - start;
            self.foe_on_path[i] = if start.distance(other).raw() < NEAR {
                let to_other = other - start;
                !path.is_nonzero()
                    || !to_other.is_nonzero()
                    || path.normalize().dot(to_other.normalize()).raw() >= PATH_COS
            } else {
                spheres_meet(start, path, PATH_RADIUS, other, Vec3::ZERO, PATH_RADIUS).is_some()
            };
        }
        if let Some(scoring) = scoring {
            self.score(i, points[i], scoring, world);
        }
        self.scan += 1;
        if self.scan >= points.len() {
            self.scan_done = true;
            self.scan = 0;
        }
    }
}

impl Survey {
    /// Les notes du repère `i` et les balles en vol (fin d'`AiScanWaypointStep`) `[CRA][code
    /// lu]`. Le repère est visé à la hauteur du bassin du Robo qui pense. Par mode : la note de
    /// la distance de l'**autre** Robo au repère, moins la pénalité (selon le rayon de l'autre
    /// vers lui), puis, pour les modes 0 et 1, × 2 × (pas avant qu'un tir de l'autre le
    /// touche, au plus 30) / 60 ; enfin entre 1 et 100.
    fn score(&mut self, i: usize, point: Vec3, scoring: Scoring, world: &CollisionWorld) {
        let aim = point + Vec3::new(Fx32::ZERO, scoring.root_height, Fx32::ZERO);
        let shot = scoring
            .shooter
            .shot_steps(aim, scoring.radius, world)
            .min(MAX_SHOT_STEPS);
        let profile = scoring.profile;
        for mode in 0..3 {
            let distance = scoring.other.distances[i];
            let mut score = distance_score(distance, profile.waypoint_score[mode]);
            let penalty = profile.waypoint_penalty[mode][usize::from(!scoring.other.blocked[i])];
            score = score.wrapping_sub(penalty >> 12);
            if mode < 2 && shot > 0 {
                // `Div32Signed` : arrondie vers zéro.
                score = score.wrapping_mul(shot).wrapping_mul(2) / 60;
            }
            self.scores[mode][i] = score.clamp(1, TOP_SCORE);
        }
        self.bullet_steps[i] =
            scoring
                .shooter
                .bullet_steps(aim, Vec3::ZERO, scoring.radius, world, scoring.rand);
    }
}

/// La note d'une distance (`AiWaypointDistanceScore`, `0x02108600`) `[CRA][code lu]` : 0 hors
/// de `]x0 ; x2[` ; sinon une rampe de 0 à 100,0 entre `x0` et `x1`, et de 100,0 à 0 entre `x1`
/// et `x2` (la seconde seulement si la première ne rend rien de positif), en entier.
pub fn distance_score(distance: Fx32, [x0, x1, x2]: [i32; 3]) -> i32 {
    let x = distance.raw();
    if !(x0 < x && x < x2) {
        return 0;
    }
    let top = TOP_SCORE << 12;
    let mut score = ramp(x, x0, x1, 0, top);
    if score < 1 {
        score = ramp(x, x1, x2, top, 0).max(0);
    }
    score >> 12
}

/// `AiLinearRamp` (`0x02108678`) : de `y0` en `a` à `y1` en `b`, pour `a < x ≤ b` (`FX_Div`,
/// puis produit arrondi) ; −1 hors de là ; 0 si `b ≤ a`.
fn ramp(x: i32, a: i32, b: i32, y0: i32, y1: i32) -> i32 {
    if a >= x || x > b {
        return -1;
    }
    let span = b.wrapping_sub(a);
    if span <= 0 {
        return 0;
    }
    let t = Fx32::from_raw(x.wrapping_sub(a)).div(Fx32::from_raw(span));
    let product = i64::from(y1.wrapping_sub(y0)) * i64::from(t.raw()) + 0x800;
    y0.wrapping_add((product >> 12) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_waypoint_per_refresh_in_turn() {
        let base = vec![Vec3::from_raw([4096, 0, 0]), Vec3::from_raw([0, 0, 8192])];
        let mut waypoints = Waypoints::new(base.clone(), vec![None, None]);
        // Au départ : les places de base, le repère 0 rafraîchi le premier.
        assert_eq!(
            (waypoints.points.clone(), waypoints.next),
            (base.clone(), 0)
        );
        let empty = CollisionWorld::default();
        waypoints.refresh(&empty);
        assert_eq!(waypoints.next, 1);
        waypoints.refresh(&empty);
        waypoints.refresh(&empty);
        // Rien sous eux (monde vide) : leurs places de base ; le tour recommence au repère 0.
        assert_eq!((waypoints.points.clone(), waypoints.next), (base, 1));
    }

    #[test]
    fn distance_score_is_a_triangle() {
        let fx = |n: i32| n << 12;
        let params = [fx(10), fx(20), fx(40)];
        let at = |n: i32| distance_score(Fx32::from_raw(fx(n)), params);
        // Hors du triangle, au sommet, à mi-pente de chaque côté.
        assert_eq!(
            [at(10), at(40), at(20), at(15), at(30)],
            [0, 0, 100, 50, 50]
        );
    }
}
