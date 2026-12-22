//! Les collisions avec l'arène (Phase 6, EXP-018) : le monde des collisions, et les
//! questions que le jeu lui pose.
//!
//! Image : une maquette en fil de fer de l'arène (des triangles). Le jeu y lance des
//! **segments** (« si je trace un trait d'ici à là, que touche-t-il en premier ? » : le sol
//! sous un Robo, la ligne de vue entre les deux Robos) et y fait glisser la **bulle** de
//! chaque Robo ([`CollisionWorld::sweep_sphere`], qui essaie la bulle contre chaque triangle
//! proche : [`Triangle::sweep_sphere`]).
//!
//! Le monde est construit depuis la ROM par `hadron_assets::load_collision_world`, identique
//! à celui que le jeu range en mémoire (EXP-018, relevé 2).

use hadron_fx::{Fx32, Vec3};

/// Un triangle de collision (`0x30` octets dans le jeu : normale, puis 3 sommets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    /// Longueur 1, tournée vers l'endroit de la face.
    pub normal: Vec3,
    pub vertices: [Vec3; 3],
}

/// Un objet de collision : un os du modèle et ses triangles (une « entrée » du jeu, `0x24`
/// octets : numéro d'objet, nombre de triangles, liste, boîte min, boîte max).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollisionObject {
    /// Numéro de l'os dans le modèle (le numéro d'objet du jeu).
    pub bone: usize,
    /// Nom de l'os (`msh_area`, `msh_obj1`…).
    pub name: String,
    pub triangles: Vec<Triangle>,
    /// La boîte qui enferme tous les sommets.
    pub min: Vec3,
    pub max: Vec3,
    /// La translation de la matrice de l'objet (`objet + 0x74`) : (0 ; 0 ; 0) au repos ;
    /// un objet mobile ([`crate::arena::ArenaMotion`]) la change à chaque pas. Triangles et
    /// boîte restent ceux du repos : le segment et le balayage travaillent dans le repère de
    /// l'objet (points transportés par la matrice inverse `+0xA4`), ce qui revient, pour une
    /// translation, à retirer ce décalage `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 10).
    pub offset: Vec3,
    /// La translation du pas d'avant (inverse du pas d'avant `+0xF8`, recopiée à chaque pas) :
    /// de quoi emporter un Robo posé dessus ([`CollisionObject::carry`]).
    pub previous: Vec3,
    /// La rotation de la matrice de l'objet (`+0x50`, ordre de la DS, `position × matrice`) :
    /// celle de l'os dans le modèle des collisions ; `None` : l'identité (presque tous les
    /// objets) `[CRA][CONFIRMÉ EXP-036]` (vidage de `stage033` : le tapis tourné de 15,5°).
    pub rotation: Option<[i32; 9]>,
    /// Un tapis (`msh_belt`) : sa direction (`objet + 0x2C`, longueur 1), la 3ᵉ ligne de la
    /// rotation de son os (ordre de la DS ; (0 ; 0 ; 1) sans rotation) `[CRA][CONFIRMÉ
    /// EXP-036]` (vidages : `stage015` (0 ; 0 ; 4 096), `stage033` (0 ; −1 095 ; 3 947)).
    pub belt: Option<Vec3>,
    /// Le mot `+0x00` : 0 = objet **éteint**, sauté par le segment et le balayage
    /// (`0x0202F7DC`, `0x0202F0FC`) `[CRA][CONFIRMÉ EXP-036]` (code lu). 1 au chargement ;
    /// dans une arène dont le décor a une animation de visibilité, la case de l'os du même
    /// nom à l'image en cours, écrite à chaque tour avant les Robos
    /// ([`crate::arena::Visibility::word`] ; relevé 14 : bûche de `stage033`, 603 tours).
    pub shown: u32,
    /// Les PV de l'objet (`+0x1C`, 210 au chargement pour tous les objets) : seuls ceux d'une
    /// caisse (`msh_wbox`) diminuent, sous les balles ([`crate::gun::CrateHit`]) ; à 0 ou
    /// moins, le passage du décor l'éteint au tour suivant ([`crate::arena::ArenaMotion::apply`])
    /// `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 1 : 210 partout).
    pub hp: i32,
}

/// Les PV d'un objet de collision au chargement (`objet + 0x1C`) `[CRA][CONFIRMÉ EXP-036]`
/// (relevé 1 : 210 dans toutes les arènes vues).
pub const OBJECT_HP: i32 = 210;

impl CollisionObject {
    /// L'objet compte-t-il pour les collisions (mot `+0x00` non nul) ?
    pub fn is_shown(&self) -> bool {
        self.shown != 0
    }

    /// L'objet est-il le contour de l'arène (`objet + 0x04` = 1, recopié en `monde + 0x8800`
    /// au contact) ? Le glissement au sol en dépend. Le drapeau suit la famille du nom de
    /// l'os `[CRA][CONFIRMÉ EXP-036]` (relevé 1 : un drapeau par famille, 8 arènes).
    pub fn is_area(&self) -> bool {
        self.name.starts_with("msh_area")
    }

    /// Une caisse (`msh_wbox` : `objet + 0x0C` = 1) : les balles qui s'y arrêtent l'usent
    /// (`0x0202EE80`) `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 1).
    pub fn is_wbox(&self) -> bool {
        self.name.starts_with("msh_wbox")
    }

    /// Un objet qui blesse (`msh_dmg` : lave, piliers de feu ; `objet + 0x08` = 1, recopié en
    /// `monde + 0x8804` au contact) `[CRA][CONFIRMÉ EXP-036]` (relevés 1 et 16).
    pub fn is_dmg(&self) -> bool {
        self.name.starts_with("msh_dmg")
    }

    /// L'objet est-il de la glace (`msh_ice`, `objet + 0x14` = 1, recopié en `monde +
    /// 0x880C` au contact) ? `UpdateRobo` en tire les réglages du mouvement du pas suivant
    /// `[CRA][CONFIRMÉ EXP-036]` (relevés 1, 5 et 6, code lu `0x020F95E4`).
    pub fn is_ice(&self) -> bool {
        self.name.starts_with("msh_ice")
    }

    /// L'objet pousse-t-il (`msh_push`, `objet + 0x18` = 1, recopié en `monde + 0x8810`) ?
    /// Un Robo qui le touche met en route son mouvement (`0x02025D2C` → `0x0202EE00`)
    /// `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 10).
    pub fn is_push(&self) -> bool {
        self.name.starts_with("msh_push")
    }

    /// De combien l'objet a bougé pendant ce pas : la poussée du sol d'un Robo posé dessus
    /// (`S + 0xA0`, `0x02026790` : la position passée par l'inverse du pas d'avant puis la
    /// matrice actuelle, moins la position) ; pour une translation, `offset − previous`
    /// `[CRA][CONFIRMÉ EXP-036]` (relevé 10 : le déplacement du bloc, au bit près).
    ///
    /// Objet tourné : le point `p` (`S + 0x70`) passe par l'inverse d'avant (`+0xF8`,
    /// `MTX_Inverse43` de la matrice d'avant), puis par la matrice actuelle (`+0x50`), moins `p`
    /// (`0x02026790`, bloc résultat `+0x8834` puis `+0x8864`). L'aller-retour arrondi ne
    /// revient pas tout à fait à `p`, même immobile `[CRA][code lu ; CONFIRMÉ : film
    /// `leg_leg001_stage033`, la rivière pousse (0 ; −877 ; 3 170) et non (0 ; −876 ; 3 158)]`.
    pub fn carry(&self, p: Vec3) -> Vec3 {
        let Some(r) = self.rotation else {
            // Sans rotation, l'aller-retour est exact.
            return self.offset - self.previous;
        };
        let Some(inverse) = inverse_43(r, self.previous) else {
            return Vec3::ZERO;
        };
        mult_vec43(mult_vec43(p, inverse), matrix_43(r, self.offset)) - p
    }

    /// Un point du monde dans le repère de l'objet : `MTX_MultVec43` par la matrice inverse
    /// `+0xA4`, que le jeu calcule par `MTX_Inverse43` de `+0x50` à chaque passage du décor
    /// (`0x0202EB74`) `[CRA][code lu]` ; pas la transposée : les arrondis diffèrent.
    fn to_local(&self, p: Vec3) -> Vec3 {
        match self.rotation.and_then(|r| inverse_43(r, self.offset)) {
            Some(inverse) => mult_vec43(p, inverse),
            // Sans rotation (ou déterminant nul, impossible pour une rotation).
            None => p - self.offset,
        }
    }

    /// La place des débris d'une caisse qui casse (`BulletHitCrate`, `0x02025D74`–`0x02025DEC`) :
    /// le milieu de sa boîte (les deux coins additionnés, puis chaque composante décalée d'un
    /// bit, `asr`), 3,5 plus haut, passé par la matrice de l'objet (`MTX_MultVec43`)
    /// `[CRA][code lu ; EXP-047]` (boîte du jeu `monde + 0x2580` = celle des sommets
    /// `[CRA][vérifiée : débris 128 relevés sur 128 identiques au jeu, EXP-047]`).
    pub fn debris_place(&self) -> Vec3 {
        let sum = (self.min + self.max).raw();
        let [x, y, z] = sum.map(|c| c >> 1);
        self.to_world(Vec3::from_raw([x, y.wrapping_add(0x3800), z]))
    }

    /// Un point du repère de l'objet dans le monde (`MTX_MultVec43` par la matrice `+0x50`).
    pub fn to_world(&self, p: Vec3) -> Vec3 {
        match self.rotation {
            None => p + self.offset,
            Some(m) => mult_vec33(p, m) + self.offset,
        }
    }

    /// Une direction du monde dans le repère de l'objet : `MTX_MultVec33` par l'inverse
    /// `+0xD4`, calculée par `MTX_Inverse33` (`0x02068D30`) de `+0x80` (`0x0202EB80`), même
    /// arithmétique que la partie 3 × 3 de `MTX_Inverse43` `[CRA][code lu]`.
    fn direction_to_local(&self, v: Vec3) -> Vec3 {
        match self.rotation.and_then(|r| inverse_43(r, Vec3::ZERO)) {
            Some(inverse) => mult_vec33(v, std::array::from_fn(|k| inverse[k])),
            None => v,
        }
    }

    /// Une direction (normale) du repère de l'objet dans le monde (`MTX_MultVec33`, `+0x80`).
    fn direction_to_world(&self, v: Vec3) -> Vec3 {
        self.rotation.map_or(v, |m| mult_vec33(v, m))
    }
}

/// `MTX_MultVec33` (`0x02068B10`) : `v × m` (ordre de la DS, vecteur ligne), chaque
/// coordonnée = somme des trois produits sur 64 bits, décalée de 12 (tronquée).
fn mult_vec33(v: Vec3, m: [i32; 9]) -> Vec3 {
    let [x, y, z] = v.raw().map(i64::from);
    Vec3::from_raw(std::array::from_fn(|j| {
        let sum = x * i64::from(m[j]) + y * i64::from(m[3 + j]) + z * i64::from(m[6 + j]);
        (sum >> 12) as i32
    }))
}

/// La matrice 4 × 3 d'un objet (ordre de la DS) : la rotation `r`, puis la translation `t`.
fn matrix_43(r: [i32; 9], t: Vec3) -> [i32; 12] {
    let t = t.raw();
    std::array::from_fn(|k| if k < 9 { r[k] } else { t[k - 9] })
}

/// `MTX_Inverse43` de la matrice (`r`, `t`) ; `None` si son déterminant est nul.
fn inverse_43(r: [i32; 9], t: Vec3) -> Option<[i32; 12]> {
    hadron_fx::billboard::inverse_4x3(&matrix_43(r, t))
}

/// `MTX_MultVec43` : `v × m`, rotation puis translation.
pub(crate) fn mult_vec43(v: Vec3, m: [i32; 12]) -> Vec3 {
    mult_vec33(v, std::array::from_fn(|k| m[k])) + Vec3::from_raw([m[9], m[10], m[11]])
}

/// Le monde des collisions d'une arène. Chaque objet a sa matrice : la pose de repos de son
/// os (translation, rotation), puis son mouvement (EXP-036, palier 3) ; au garage, toutes
/// valent l'identité `[CRA][CONFIRMÉ EXP-018]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollisionWorld {
    pub objects: Vec<CollisionObject>,
}

/// Ce qu'un segment a touché en premier (le bloc de résultats du monde, `+0x87FC`…).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RayHit {
    /// Le point touché, **reculé de 0,1** le long du segment (`+0x88AC`) : c'est pourquoi un
    /// Robo posé sur un sol à 0 se tient à y = 0,1 (410).
    pub point: Vec3,
    /// La normale du triangle touché (`+0x88A0`).
    pub normal: Vec3,
    /// La distance du départ au point touché, avant le recul (`+0x88B8`).
    pub distance: Fx32,
    /// Le numéro de l'objet touché, dans [`CollisionWorld::objects`] (`+0x820`).
    pub object: usize,
}

/// Le recul du point touché, le long du segment : −410 (−0,1) `[CRA][CONFIRMÉ EXP-018]`.
const RAY_BACKOFF: Fx32 = Fx32::from_raw(-410);

/// Ce que le balayage de la bulle a trouvé (réponse 2 de `0x0202EF00` ; le bloc de résultats
/// du monde, comme pour [`RayHit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SweepHit {
    /// Où mettre le centre de la bulle (`+0x88AC`).
    pub center: Vec3,
    /// La direction dans laquelle le décor repousse la bulle, longueur 1 (`+0x88A0`).
    pub normal: Vec3,
    /// Arrêtée en chemin : la distance parcourue ; repoussée : la profondeur, au plus le
    /// rayon ; négative si la bulle ne bougeait pas (`+0x88B8`).
    pub distance: Fx32,
    /// Le dernier objet noté (`+0x820`).
    pub object: usize,
}

/// La marge des boîtes, et l'écart gardé entre la bulle et le décor : `0x200` (0,125)
/// `[CRA][CONFIRMÉ EXP-018]` (d'où l'arrêt à « rayon + 0x200 » du relevé 1).
const SWEEP_MARGIN: Fx32 = Fx32::from_raw(0x200);

/// Deux contacts « arrêtée en chemin » à moins de `0x40` l'un de l'autre comptent ensemble.
const SWEEP_TIE: Fx32 = Fx32::from_raw(0x40);

/// Ce que le balayage garde d'un triangle à l'autre (le bloc de résultats du monde).
struct SweepBlock {
    center: Vec3,
    normal: Vec3,
    distance: Fx32,
    object: usize,
}

/// Ce que la bulle a rencontré sur un triangle (réponse 4 de `0x0203443C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Où mettre le centre de la bulle pour qu'elle ne traverse pas le triangle.
    pub center: Vec3,
    /// La distance du départ à ce centre, **signée** : négative quand la bulle est
    /// repoussée hors du triangle (elle s'y enfonçait), positive quand elle est arrêtée en
    /// chemin avant de le toucher.
    pub distance: Fx32,
}

impl Triangle {
    /// La bulle de rayon `radius`, qui va de `from` à `to`, rencontre-t-elle le triangle ?
    /// (`0x0203443C`, main) `[CRA][CONFIRMÉ EXP-018]` (code lu ; appels relevés reproduits :
    /// `tests/contact_trace.rs`).
    ///
    /// Image : une balle qui roule vers un panneau. On regarde d'abord le point de la balle le
    /// plus proche du panneau (`low`, le « dessous » de la balle côté face). Trois cas selon le
    /// trajet : la balle **s'approche** du plan, **s'en éloigne** (ou le longe), ou **ne bouge
    /// pas**. Dans chaque cas, on essaie d'abord la face (le point du plan est-il dans le
    /// triangle ?), puis, sinon, le bord : l'arête ou le sommet le plus proche.
    ///
    /// Remarque : quand la balle s'éloigne (ou longe le plan), le jeu ne répond que si elle
    /// **s'y enfonce déjà** au départ et à l'arrivée ; il la repousse alors à l'arrivée.
    pub fn sweep_sphere(&self, from: Vec3, to: Vec3, radius: Fx32) -> Option<Contact> {
        let n = self.normal;
        // Le centre doit être devant la face (ou dessus).
        if self.side(from) < 0 {
            return None;
        }
        let low = Vec3::mul_add(-radius, n, from);
        let delta = to - from;
        if !delta.is_nonzero() {
            return self.sphere_still(from, low, radius);
        }
        let direction = delta.normalize();
        if direction.dot(n).raw() < 0 {
            self.sphere_approaching(from, low, delta, direction, radius)
        } else {
            self.sphere_leaving(from, low, delta, radius)
        }
    }

    /// La balle s'éloigne du plan ou le longe (`0x020344D4`–`0x020347A0`) : elle ne peut que
    /// s'y enfoncer déjà ; on la repousse à l'arrivée.
    fn sphere_leaving(&self, from: Vec3, low: Vec3, delta: Vec3, radius: Fx32) -> Option<Contact> {
        let n = self.normal;
        // Le dessous de la balle doit être derrière la face au départ ET à l'arrivée.
        if self.side(low) >= 0 {
            return None;
        }
        let low_end = low + delta;
        if self.side(low_end) >= 0 {
            return None;
        }
        // On descend du dessous d'arrivée jusqu'au plan, à reculons (`−n`) : `t` ≤ 0 est
        // l'enfoncement (au plus le rayon pour compter).
        let back = -n;
        let (foot, t) = self.project(low_end, back)?;
        let pushed = |t: Fx32| Vec3::mul_add(t, back, from) + delta;
        if within(-radius, t, Fx32::ZERO) && self.contains(foot) {
            return Some(contact(from, pushed(t), -1));
        }
        // Le bord : du point du triangle le plus proche, un rayon le long de la normale
        // vers la balle de départ.
        let edge = self.nearest_feature(foot);
        let t = ray_meets_sphere(edge, n, from, radius)?;
        within(-radius, t, Fx32::ZERO).then(|| contact(from, pushed(t), -1))
    }

    /// La balle s'approche du plan (`0x020347A4`–`0x02034AFC`) : arrêtée en chemin, ou
    /// repoussée si elle s'y enfonce déjà.
    fn sphere_approaching(
        &self,
        from: Vec3,
        low: Vec3,
        delta: Vec3,
        direction: Vec3,
        radius: Fx32,
    ) -> Option<Contact> {
        let n = self.normal;
        // Où le dessous, suivant le trajet, perce-t-il le plan ? (Parallèle : rien.)
        let (mut foot, t) = self.project(low, direction)?;
        if t.raw() < 0 {
            // Le plan est « derrière » le trajet : la balle s'y enfonce déjà. On cherche le
            // pied du dessous en montant le long de la normale.
            let (up_foot, up) = self.project(low, n)?;
            if within(Fx32::ZERO, up, radius) && self.contains(up_foot) {
                return Some(contact(from, Vec3::mul_add(up, n, from), -1));
            }
            // Le jeu garde ce second pied pour la suite.
            foot = up_foot;
        } else if t <= delta.length() && self.contains(foot) {
            // Arrêtée en chemin, au plan.
            return Some(contact(from, Vec3::mul_add(t, direction, from), 1));
        }
        // Le bord : un rayon du point le plus proche vers la balle, à rebours du trajet.
        let edge = self.nearest_feature(foot);
        let t = ray_meets_sphere(edge, -direction, from, radius)?;
        if t.raw() < 0 {
            // Le bord est déjà dans la balle : on la sort le long de la normale.
            let t = ray_meets_sphere(edge, n, from, radius)?;
            return within(-radius, t, Fx32::ZERO)
                .then(|| contact(from, Vec3::mul_add(-t, n, from), -1));
        }
        (t <= delta.length()).then(|| contact(from, Vec3::mul_add(t, direction, from), 1))
    }

    /// La balle ne bouge pas (`0x02034B00`–`0x02034D70`) : comme quand elle s'approche, mais
    /// sans trajet, et sans exiger que le dessous soit derrière la face.
    fn sphere_still(&self, from: Vec3, low: Vec3, radius: Fx32) -> Option<Contact> {
        let n = self.normal;
        let back = -n;
        let (foot, t) = self.project(low, back)?;
        if within(-radius, t, Fx32::ZERO) && self.contains(foot) {
            return Some(contact(from, Vec3::mul_add(t, back, from), -1));
        }
        let edge = self.nearest_feature(foot);
        let t = ray_meets_sphere(edge, n, from, radius)?;
        within(-radius, t, Fx32::ZERO).then(|| contact(from, Vec3::mul_add(t, back, from), -1))
    }

    /// De quel côté de la face est `point` : 1 devant, −1 derrière, 0 dessus (`0x020350F0`).
    fn side(&self, point: Vec3) -> i32 {
        (point - self.vertices[0]).dot(self.normal).raw().signum()
    }

    /// Partant de `start`, le long de `direction`, où perce-t-on le plan du triangle ?
    /// Rend le point et le nombre de pas `t` (`0x02034F78`) ; `None` si l'on est parallèle.
    /// Attention : ici le produit `t · direction` est **arrondi** (`scale`), alors que le
    /// lancer de segment utilise `mul_add`, tronqué.
    fn project(&self, start: Vec3, direction: Vec3) -> Option<(Vec3, Fx32)> {
        let slope = direction.dot(self.normal);
        if slope.raw() == 0 {
            return None;
        }
        let t = (self.vertices[0] - start).dot(self.normal).div(slope);
        Some((start + direction.scale(t), t))
    }

    /// Le point (déjà dans le plan) est-il dans le triangle ? Il doit être à gauche de chaque
    /// côté, vu depuis la normale (`0x02035058` ; produit `(b − a) × (p − a)`).
    fn contains(&self, point: Vec3) -> bool {
        let [v0, v1, v2] = self.vertices;
        [(v0, v1), (v1, v2), (v2, v0)]
            .iter()
            .all(|&(a, b)| (b - a).cross(point - a).dot(self.normal).raw() >= 0)
    }

    /// Le point du bord du triangle le plus proche de `point` : d'abord les trois arêtes
    /// (`0x02035134`), puis les trois sommets ; à égalité, le premier trouvé reste.
    fn nearest_feature(&self, point: Vec3) -> Vec3 {
        let [v0, v1, v2] = self.vertices;
        let edges = [(v0, v1), (v1, v2), (v2, v0)]
            .into_iter()
            .filter_map(|(a, b)| closest_on_edge(point, a, b));
        let corners = self.vertices.into_iter().map(|v| (v, point.distance(v)));
        let mut best = (v0, Fx32::from_raw(i32::MAX));
        for (candidate, distance) in edges.chain(corners) {
            if distance.raw() >= 0 && distance < best.1 {
                best = (candidate, distance);
            }
        }
        best.0
    }
}

/// `low ≤ value ≤ high`.
fn within(low: Fx32, value: Fx32, high: Fx32) -> bool {
    low <= value && value <= high
}

/// Le contact : le centre, et sa distance au départ avec le signe voulu.
fn contact(from: Vec3, center: Vec3, sign: i32) -> Contact {
    let distance = from.distance(center);
    Contact {
        center,
        distance: if sign < 0 { -distance } else { distance },
    }
}

/// Le point du segment `a`–`b` le plus proche de `point`, et sa distance à lui ; `None` si
/// ce point serait au-delà d'un bout (`0x02035134`, `u` hors de 0..1).
fn closest_on_edge(point: Vec3, a: Vec3, b: Vec3) -> Option<(Vec3, Fx32)> {
    let side = b - a;
    let to_point = point - a;
    let u = side.dot(to_point).div(side.dot(side));
    if u.raw() < 0 || u > Fx32::ONE {
        return None;
    }
    let along = side.scale(u);
    Some((a + along, (along - to_point).length()))
}

/// Produit 64 bits arrondi, celui de `0x020355E4` : `(a·b + 0x800) >> 12`, sur 64 bits
/// (les débordements font le tour).
const fn mul64(a: i64, b: i64) -> i64 {
    a.wrapping_mul(b).wrapping_add(0x800) >> 12
}

/// Deux boules qui bougent se rencontrent-elles (`SpheresMeet`, `0x02034120`, main) ?
/// La première part de `p1` et avance de `d1` (rayon `r1`), la seconde part de `p2` et avance
/// de `d2` (rayon `r2`), pendant un même instant de 0 à 1,0. Rend l'instant de la rencontre
/// (0 si elles se touchent déjà), ou `None` (réponse 5 : pas de mouvement relatif, pas de
/// rencontre, ou hors de 0..1,0) `[CRA][code lu]` (désassemblage).
///
/// Image : `|P + t·D|² = R²`, avec `P = p1 − p2`, `D = d1 − d2`, `R = r1 + r2`, d'où
/// `t = (−b − √(b² − D·D × (P·P − R²))) / D·D`, `b = P·D`. Tout sur 64 bits, chaque produit
/// arrondi à part ([`mul64`]) ; la racine matérielle (64 bits) rend 6 bits après la virgule
/// (`<< 6`), et la division matérielle 64 bits tronque.
pub fn spheres_meet(p1: Vec3, d1: Vec3, r1: Fx32, p2: Vec3, d2: Vec3, r2: Fx32) -> Option<Fx32> {
    let m = |a: i32, b: i32| mul64(a as i64, b as i64);
    // Le jeu additionne z, puis (x + y) : sur 64 bits, l'ordre ne change rien.
    let dot = |a: [i32; 3], b: [i32; 3]| {
        m(a[2], b[2]).wrapping_add(m(a[0], b[0]).wrapping_add(m(a[1], b[1])))
    };
    let p = (p1 - p2).raw();
    let r = r1.raw().wrapping_add(r2.raw());
    let rr = m(r, r);
    let pp = dot(p, p);
    if rr.wrapping_sub(pp) >= 0 {
        return Some(Fx32::ZERO);
    }
    let d = (d1 - d2).raw();
    let dd = dot(d, d);
    if dd == 0 {
        return None;
    }
    let b = dot(p, d);
    let discriminant = mul64(b, b).wrapping_sub(mul64(dd, pp.wrapping_sub(rr)));
    if discriminant < 0 {
        return None;
    }
    let root = i64::from(hadron_fx::hardware::sqrt_floor(discriminant as u64));
    let numerator = b.wrapping_add(root << 6).wrapping_neg();
    let t = hadron_fx::hardware::div_trunc(numerator.wrapping_shl(12), dd);
    (0..=0x1000).contains(&t).then(|| Fx32::from_raw(t as i32))
}

/// Un rayon part de `origin` le long de `direction` (longueur 1) : à quel `t` entre-t-il
/// dans la boule de centre `center` et de rayon `radius` ? (`0x02033F58`) `None` : il la
/// manque, ou il en part en s'éloignant.
///
/// Image : l'équation de l'école `t² + 2bt + c = 0`, avec `b = d · direction`,
/// `c = d · d − r²` (`d` = origine − centre), d'où `t = −b − √(b² − c)`. Tout est calculé sur
/// 64 bits, chaque produit arrondi à part ; la racine (matérielle, 64 bits) d'un nombre à
/// 12 bits après la virgule n'en a plus que 6 : d'où `<< 6`.
fn ray_meets_sphere(origin: Vec3, direction: Vec3, center: Vec3, radius: Fx32) -> Option<Fx32> {
    let d = (origin - center).raw();
    let dir = direction.raw();
    let m = |a: i32, b: i32| mul64(a as i64, b as i64);
    let b = m(d[2], dir[2]).wrapping_add(m(d[0], dir[0]).wrapping_add(m(d[1], dir[1])));
    let c = m(d[2], d[2])
        .wrapping_add(m(d[0], d[0]).wrapping_add(m(d[1], d[1])))
        .wrapping_sub(m(radius.raw(), radius.raw()));
    // L'origine est hors de la boule et le rayon s'en éloigne.
    if c > 0 && b > 0 {
        return None;
    }
    let discriminant = mul64(b, b).wrapping_sub(c);
    if discriminant < 0 {
        return None;
    }
    let root = hadron_fx::hardware::sqrt_floor(discriminant as u64);
    // Sur 32 bits, comme le jeu : `−(b + (racine << 6))`.
    let t = (b as i32).wrapping_add((root << 6) as i32).wrapping_neg();
    Some(Fx32::from_raw(t))
}

impl CollisionWorld {
    /// Le premier triangle touché par le segment de `from` à `to` (`0x0202F650`, main)
    /// `[CRA][CONFIRMÉ EXP-018]` (code lu ; appels relevés reproduits : `tests/ray_trace.rs`).
    ///
    /// Image : on tire un trait de `from` vers `to`. Pour chaque objet dont la boîte croise
    /// le trait, on teste chaque triangle ; on garde l'impact le plus proche de `from`.
    /// `None` : rien touché, ou `from` = `to` (réponse 3 du jeu).
    pub fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<RayHit> {
        let delta = to - from;
        if !delta.is_nonzero() {
            return None;
        }
        let direction = delta.normalize();
        let mut best: Option<RayHit> = None;
        let mut best_distance = Fx32::from_raw(i32::MAX);
        for (index, object) in self.objects.iter().enumerate() {
            // Un objet éteint (mot `+0x00` nul) est sauté.
            if !object.is_shown() {
                continue;
            }
            // Dans le repère de l'objet (au repos, sans rotation : rien ne change).
            let (local_from, local_to) = (object.to_local(from), object.to_local(to));
            if !segment_meets_box(local_from, local_to, object) {
                continue;
            }
            let local_direction = object.direction_to_local(direction);
            for triangle in &object.triangles {
                let Some(point) =
                    segment_hits_triangle(local_from, local_to, local_direction, triangle)
                else {
                    continue;
                };
                // Le point et la normale dans le monde, la distance mesurée dans le monde.
                let point = object.to_world(point);
                let distance = (point - from).length();
                // Strictement plus proche : à égalité, le premier trouvé reste.
                if distance < best_distance {
                    best_distance = distance;
                    best = Some(RayHit {
                        point,
                        normal: object.direction_to_world(triangle.normal),
                        distance,
                        object: index,
                    });
                }
            }
        }
        best.map(|hit| RayHit {
            point: Vec3::mul_add(RAY_BACKOFF, direction, hit.point),
            ..hit
        })
    }

    /// La bulle de rayon `radius` va de `from` à `to` : où le décor la laisse-t-il ?
    /// (`0x0202EF00`, main) `[CRA][CONFIRMÉ EXP-018]` (code lu ; appels relevés reproduits :
    /// `hadron-assets/tests/sweep_trace.rs`). `None` : rien touché (réponse 3).
    ///
    /// Image : avant de pousser la balle, on tend un fil du départ à l'arrivée ; s'il touche
    /// un mur, l'arrivée recule jusque-là (on ne passe jamais au travers). Puis on essaie la
    /// balle contre chaque triangle proche :
    /// - les triangles dans lesquels elle **s'enfonce** la poussent tous ensemble : on
    ///   additionne leurs normales, et on la sort du plus profond enfoncement ;
    /// - sinon, le triangle qui l'**arrête le plus tôt** gagne ; deux arrêts presque égaux
    ///   (à `0x40` près) se partagent le point, à mi-chemin ;
    /// - enfin, la balle est écartée de `0x200` du décor.
    pub fn sweep_sphere(&self, from: Vec3, to: Vec3, radius: Fx32) -> Option<SweepHit> {
        let mut block = SweepBlock {
            center: from,
            normal: Vec3::ZERO,
            distance: Fx32::from_raw(i32::MAX),
            // Le jeu y laisse une ancienne valeur ; elle est toujours réécrite avant une
            // réponse 2.
            object: 0,
        };
        let delta = to - from;
        let moving = delta.is_nonzero();
        // Le fil : son impact devient l'état de départ du bloc (le lancer le remplit).
        let mut ray_hit = false;
        let end = match self.cast_ray(from, to) {
            Some(hit) => {
                ray_hit = true;
                block = SweepBlock {
                    center: hit.point,
                    normal: hit.normal,
                    distance: hit.distance,
                    object: hit.object,
                };
                hit.point
            }
            None => to,
        };

        let mut pushes = Vec3::ZERO;
        let mut deepest = Fx32::from_raw(i32::MAX);
        for (index, object) in self.objects.iter().enumerate() {
            // Un objet éteint (mot `+0x00` nul) est sauté.
            if !object.is_shown() {
                continue;
            }
            // Dans le repère de l'objet (au repos, sans rotation : rien ne change).
            let (local_from, local_end) = (object.to_local(from), object.to_local(end));
            if !sweep_meets_box(local_from, local_end, radius, object) {
                continue;
            }
            for triangle in &object.triangles {
                let Some(mut contact) = triangle.sweep_sphere(local_from, local_end, radius) else {
                    continue;
                };
                // Centre ramené dans le monde ; la normale du triangle aussi (plus bas)
                // (vérifié : code lu, `SweepSphere` à 0x0202EF00, qui ramène les points par la matrice
                // monde de l'objet et la normale par sa partie rotation seule).
                contact.center = object.to_world(contact.center);
                let triangle = &Triangle {
                    normal: object.direction_to_world(triangle.normal),
                    vertices: triangle.vertices,
                };
                if contact.distance.raw() < 0 {
                    // Repoussée : on additionne, on garde le plus profond.
                    pushes += triangle.normal;
                    deepest = deepest.min(contact.distance);
                    block.object = index;
                } else if contact.distance < block.distance - SWEEP_TIE {
                    // Arrêtée plus tôt que tout le reste : ce triangle gagne.
                    block = SweepBlock {
                        center: contact.center,
                        normal: triangle.normal,
                        distance: contact.distance,
                        object: index,
                    };
                } else if contact.distance <= block.distance + SWEEP_TIE {
                    // Presque à égalité : le point à mi-chemin (division arrondie vers zéro),
                    // les normales additionnées ; la distance et l'objet restent.
                    let sum = (block.center + contact.center).raw();
                    block.center = Vec3::from_raw(sum.map(|c| c.wrapping_div(2)));
                    block.normal += triangle.normal;
                }
            }
        }

        if pushes.is_nonzero() {
            let normal = pushes.normalize();
            // La profondeur, rendue positive et bornée par le rayon.
            let depth = (-deepest).min(radius);
            return Some(SweepHit {
                center: Vec3::mul_add(depth, normal, from),
                normal,
                distance: still_negative(depth, moving),
                object: block.object,
            });
        }
        if block.distance.raw() < i32::MAX && block.normal.is_nonzero() {
            let normal = block.normal.normalize();
            return Some(SweepHit {
                center: Vec3::mul_add(SWEEP_MARGIN, normal, block.center),
                normal,
                distance: still_negative(block.distance, moving),
                object: block.object,
            });
        }
        // Normale nulle après un impact du fil : jamais vu `[INCONNU]` ; le jeu répond 2
        // avec le bloc tel quel.
        ray_hit.then_some(SweepHit {
            center: block.center,
            normal: block.normal,
            distance: block.distance,
            object: block.object,
        })
    }
}

/// Une bulle immobile rend sa distance négative (si elle ne l'est pas déjà).
fn still_negative(distance: Fx32, moving: bool) -> Fx32 {
    if !moving && distance.raw() > 0 {
        -distance
    } else {
        distance
    }
}

/// Le test rapide du balayage : sur chaque axe, l'intervalle du trajet élargi du rayon
/// croise-t-il celui de la boîte élargie de `0x200` ?
fn sweep_meets_box(from: Vec3, to: Vec3, radius: Fx32, object: &CollisionObject) -> bool {
    let (a, b, r) = (from.raw(), to.raw(), radius.raw());
    let (lo, hi) = (object.min.raw(), object.max.raw());
    let margin = SWEEP_MARGIN.raw();
    (0..3).all(|k| {
        let (low, high) = if a[k] <= b[k] {
            (a[k].wrapping_sub(r), b[k].wrapping_add(r))
        } else {
            (b[k].wrapping_sub(r), a[k].wrapping_add(r))
        };
        high >= lo[k].wrapping_sub(margin) && hi[k].wrapping_add(margin) >= low
    })
}

/// Le test rapide : sur chaque axe, l'intervalle du segment croise-t-il celui de la boîte ?
/// (sans marge, contrairement au balayage de la bulle).
fn segment_meets_box(from: Vec3, to: Vec3, object: &CollisionObject) -> bool {
    let (a, b) = (from.raw(), to.raw());
    let (lo, hi) = (object.min.raw(), object.max.raw());
    (0..3).all(|k| {
        let (low, high) = if a[k] < b[k] {
            (a[k], b[k])
        } else {
            (b[k], a[k])
        };
        high >= lo[k] && hi[k] >= low
    })
}

/// Le rayon du stylet contre une forme d'un modèle de touche (`RayPickShapeCallback`,
/// `0x0202E678`, et sa boucle `RayPickShapeTriangles`, `0x0202DD00`) `[CRA][code lu]`.
///
/// Image : au lieu de déplacer chaque triangle dans le monde, on ramène le rayon dans le
/// repère de la forme (l'inverse de sa matrice `matrix`), on y cherche le triangle percé le
/// plus près du départ, puis on renvoie ce point dans le monde.
///
/// Tout en fx32, comme le jeu : `MTX_Inverse43`, `MTX_MultVec43` du segment `near` → `far`
/// (monde), `VEC_Normalize` de sa direction ; chaque triangle de `triangles` (repère de la
/// forme, dans l'ordre de la liste d'affichage) testé par `RayVsTriangle` ; le plus proche
/// gardé par `VEC_Mag` dans le repère de la forme (strictement plus petit, borne 0xFFFF000) ;
/// rend ce point remis dans le monde, sa distance au point proche (monde), et la normale du
/// triangle (repère de la forme).
pub fn ray_pick_shape(
    matrix: &[i32; 12],
    triangles: &[Triangle],
    near: Vec3,
    far: Vec3,
) -> Option<(Vec3, Fx32, Vec3)> {
    // Le jeu s'arrête (`OS_Terminate`) sur une matrice sans inverse ; nous, rien de touché.
    let inv = hadron_fx::billboard::inverse_4x3(matrix)?;
    let (from, to) = (mult_vec43(near, inv), mult_vec43(far, inv));
    if to == from {
        return None;
    }
    let direction = (to - from).normalize();
    let mut nearest: Option<(Vec3, i32, Vec3)> = None;
    for t in triangles {
        if let Some(p) = segment_hits_triangle(from, to, direction, t) {
            let d = p.distance(from).raw();
            if d < nearest.map_or(0xFFF_F000, |n| n.1) {
                nearest = Some((p, d, t.normal));
            }
        }
    }
    let (p, _, normal) = nearest?;
    let world = mult_vec43(p, *matrix);
    Some((world, world.distance(near), normal))
}

/// Le segment `from` → `to` (de direction `direction`, longueur 1) traverse-t-il le
/// triangle ? Rend le point d'impact (`0x02034D7C`, main ; réponse 4 = oui, 5 = non)
/// `[CRA][CONFIRMÉ EXP-018]`.
///
/// Image : le départ doit être devant la face, l'arrivée derrière (ou dessus) ; on cherche
/// où le trait perce le plan du triangle, puis on vérifie que ce point est à l'intérieur :
/// vu depuis la normale, il doit être à gauche de chacun des trois côtés.
fn segment_hits_triangle(
    from: Vec3,
    to: Vec3,
    direction: Vec3,
    triangle: &Triangle,
) -> Option<Vec3> {
    let n = triangle.normal;
    let [v0, v1, v2] = triangle.vertices;
    // Distance (signée) du départ au plan, vue depuis la face : il faut être devant.
    let ahead = (v0 - from).dot(n);
    if ahead.raw() >= 0 {
        return None;
    }
    // L'arrivée ne doit pas être devant.
    if n.dot(to - v0).raw() > 0 {
        return None;
    }
    let slope = direction.dot(n);
    if slope.raw() == 0 {
        return None;
    }
    let t = ahead.div(slope);
    let point = Vec3::mul_add(t, direction, from);
    // À l'intérieur : les trois côtés, dans l'ordre du jeu.
    let (a, b, c) = (v0 - point, v1 - point, v2 - point);
    for (p, q) in [(a, b), (b, c), (c, a)] {
        if p.cross(q).dot(n).raw() < 0 {
            return None;
        }
    }
    Some(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spheres_meet_on_the_way_or_not() {
        let fx = |v: i32| Fx32::from_raw(v << 12);
        let v = |x: i32, z: i32| Vec3::new(fx(x), Fx32::ZERO, fx(z));
        let ten = fx(10);
        // Déjà l'une dans l'autre : instant 0.
        assert_eq!(
            spheres_meet(v(0, 0), v(50, 0), ten, v(15, 0), Vec3::ZERO, ten),
            Some(Fx32::ZERO)
        );
        // De (0 ; 0) à (100 ; 0), l'autre en (50 ; 0) : rencontre à 30, soit 0,3 du chemin.
        let t = spheres_meet(v(0, 0), v(100, 0), ten, v(50, 0), Vec3::ZERO, ten).unwrap();
        assert!((t.raw() - 1229).abs() <= 1, "{t:?}");
        // Le chemin passe à 25 de l'autre (> 20) : pas de rencontre ; trop court : non plus.
        assert_eq!(
            spheres_meet(v(0, 0), v(100, 0), ten, v(50, 25), Vec3::ZERO, ten),
            None
        );
        assert_eq!(
            spheres_meet(v(0, 0), v(20, 0), ten, v(50, 0), Vec3::ZERO, ten),
            None
        );
        // Pas de mouvement relatif.
        assert_eq!(
            spheres_meet(v(0, 0), Vec3::ZERO, ten, v(50, 0), Vec3::ZERO, ten),
            None
        );
    }
}
