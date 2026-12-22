//! Le monde des collisions d'une arène, construit depuis son modèle `stageNNN_HIT`
//! (Phase 6, EXP-018), tel que le jeu le range en mémoire.
//!
//! Image : une maquette en fil de fer. Chaque obstacle (un os du modèle : murs, sol, murets,
//! blocs de la caisse) devient un **objet**, avec sa liste de **triangles** et la boîte qui
//! l'enferme. Chaque triangle garde ses 3 coins et sa **normale** (la flèche de longueur 1
//! perpendiculaire à sa face, tournée vers l'endroit). Le balayage de la bulle d'un Robo
//! (`0x0202EF00`) et le lancer de segment (`0x0202F650`) travaillent sur ces données.
//!
//! Ce que le vidage de la RAM montre (EXP-018, relevé 2) `[CRA][CONFIRMÉ EXP-018]` : un
//! objet par os portant un morceau, dans l'ordre du programme du modèle ; un quadrilatère
//! (a, b, c, d) donne les triangles (a, b, c) puis (a, c, d) ; sommets en coordonnées du
//! monde, en virgule fixe 20.12 ; boîte = plus petites et plus grandes coordonnées.
//! Comment le jeu calcule sommets et normales : voir [`load_collision_world`].

use hadron_formats::{Primitive, PrimitiveKind, read_models};
use hadron_fx::Vec3;
use hadron_rom::Rom;
// Les types vivent dans la simulation (qui s'en sert, sans dépendre de la ROM) ; ici, on
// les remplit seulement.
use hadron_sim::collision::{CollisionObject, CollisionWorld, Triangle};

use crate::{AssetError, plain_file};

/// Construit le monde des collisions depuis le modèle `path`
/// (`stage/stage018_HIT.lz/stg.nsbmd` pour l'arène du garage).
///
/// `[CRA][vérifiée : vidage de l'arène du garage, `tests/collision_world.rs`]` :
/// - sommet du monde = sommet du fichier (4.12) × facteur d'agrandissement de l'en-tête,
///   `>> 12` ; les os de ce modèle sont à l'identité (matrices des objets du jeu aussi) ;
/// - normale = la normale du fichier au premier sommet du triangle (commande `NORMAL`,
///   1.9 : 511 pour « presque 1,0 »), × 8 puis `VEC_Normalize` : le jeu range exactement
///   ±1,0 (4 096). Toutes les faces de cette arène sont alignées sur les axes : la formule
///   n'est vérifiée que sur elles.
pub fn load_collision_world(rom: &Rom, path: &str) -> Result<CollisionWorld, AssetError> {
    let invalid = |source| AssetError::Format {
        path: path.to_owned(),
        source,
    };
    let bytes = plain_file(rom, path)?;
    let model = read_models(&bytes)
        .map_err(invalid)?
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(path.to_owned()))?;
    let skeleton = model.skeleton().map_err(invalid)?;
    let scale = i64::from(model.up_scale);
    let world = |raw: [i32; 3]| Vec3::from_raw(raw.map(|c| ((i64::from(c) * scale) >> 12) as i32));

    let rest = rest_world(&model.bones, &skeleton.parents);
    let mut objects: Vec<CollisionObject> = Vec::new();
    for (index, draw) in model.draw_calls().into_iter().enumerate() {
        let bone = skeleton.draws[index].0.unwrap_or(0);
        let mut triangles = Vec::new();
        for primitive in &model.pieces[draw.piece].primitives {
            for [a, b, c] in collision_triangles(primitive) {
                let vertices = [a, b, c].map(|i| world(primitive.vertices[i].position));
                // La normale du fichier (1.9 : 512 = 1,0) au premier sommet, passée en 20.12
                // (× 8) puis ramenée à une longueur de 1 ; sans normale, celle des côtés.
                let normal = match primitive.vertices[a].normal {
                    Some(n) => Vec3::from_raw(n.map(|c| i32::from(c) << 3)).normalize(),
                    None => {
                        let [a, b, c] = vertices;
                        (b - a).cross(c - a).normalize_or_up()
                    }
                };
                triangles.push(Triangle { normal, vertices });
            }
        }
        // La boîte, coordonnée par coordonnée.
        let (mut min, mut max) = ([i32::MAX; 3], [i32::MIN; 3]);
        for v in triangles.iter().flat_map(|t| t.vertices) {
            for (k, c) in v.raw().into_iter().enumerate() {
                min[k] = min[k].min(c);
                max[k] = max[k].max(c);
            }
        }
        objects.push(CollisionObject {
            bone,
            name: model.bones[bone].name.clone(),
            triangles,
            min: Vec3::from_raw(min),
            max: Vec3::from_raw(max),
            // La matrice de l'objet = la matrice-monde de repos de son os, composée le long
            // de ses parents (EXP-036, palier 3).
            offset: Vec3::from_raw(rest[bone].1),
            previous: Vec3::from_raw(rest[bone].1),
            rotation: (rest[bone].0 != IDENTITY).then_some(rest[bone].0),
            belt: model.bones[bone]
                .name
                .starts_with("msh_belt")
                .then(|| Vec3::from_raw([rest[bone].0[6], rest[bone].0[7], rest[bone].0[8]])),
            // Allumé au chargement (relevé 1 : 1 partout) ; la visibilité du décor le
            // réécrit (`ArenaMotion::apply`).
            shown: 1,
            hp: hadron_sim::collision::OBJECT_HP,
        });
    }
    Ok(CollisionWorld { objects })
}

/// Le découpage en triangles **du monde des collisions**, qui diffère de celui du dessin
/// pour les bandes de quadrilatères `[CRA][CONFIRMÉ EXP-018]` (vidage, muret en L) :
/// - quadrilatère (a, b, c, d) : (a, b, c) puis (a, c, d), comme le dessin ;
/// - bande de quadrilatères : chaque nouvelle paire en zigzag, (0, 1, 2), (2, 1, 3),
///   (2, 3, 4), (4, 3, 5)… (le dessin, lui, coupe le quadrilatère (0, 1, 3, 2) par l'autre
///   diagonale) ;
/// - triangles et bandes de triangles : comme le dessin (absents de cette
///   arène ; vérifié : code lu à 0x0202FB24, `CollisionEntryFromDisplayList`, dont les
///   cas triangles, quadrilatères et bande de triangles donnent le même découpage).
fn collision_triangles(primitive: &Primitive) -> Vec<[usize; 3]> {
    match primitive.kind {
        PrimitiveKind::QuadStrip => {
            let pairs = primitive.vertices.len() / 2;
            (1..pairs)
                .flat_map(|k| {
                    let (a, b, c, d) = (2 * k - 2, 2 * k - 1, 2 * k, 2 * k + 1);
                    [[a, b, c], [c, b, d]]
                })
                .collect()
        }
        _ => primitive.triangles(),
    }
}

/// La rotation identité, en 20.12, dans l'ordre de la DS.
const IDENTITY: [i32; 9] = [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000];

/// La matrice-monde de repos de chaque os : (rotation, translation), en entiers, dans
/// l'ordre de la DS (`position × matrice`) : la matrice locale de l'os (sa rotation et son
/// déplacement de repos), puis celle de son parent, jusqu'à la racine ; chaque produit sur 64
/// bits, décalé de 12 (tronqué) `[CRA][CONFIRMÉ EXP-036]` (vidages : `msh_obj9` de `stage033`,
/// le tapis tourné ; `stage028` : racine montée de 5, `msh_area` redescendu de 5 sous elle,
/// Robo du jeu à 5,1 sur les autres objets) ; l'arrondi d'une chaîne tournée et déplacée à la
/// fois n'est pas relevé `[HYPOTHÈSE, hors d'atteinte : aucun relevé n'a de chaîne à la fois tournée et déplacée]`.
pub(crate) fn rest_world(
    bones: &[hadron_formats::Bone],
    parents: &[Option<usize>],
) -> Vec<([i32; 9], [i32; 3])> {
    fn compute(
        bone: usize,
        bones: &[hadron_formats::Bone],
        parents: &[Option<usize>],
        world: &mut [Option<([i32; 9], [i32; 3])>],
    ) -> ([i32; 9], [i32; 3]) {
        if let Some(w) = world[bone] {
            return w;
        }
        let local_r = bones[bone]
            .rotation
            .as_ref()
            .and_then(|r| r.to_raw())
            .unwrap_or(IDENTITY);
        let local_t = bones[bone].translation.unwrap_or([0; 3]);
        let w = match parents.get(bone).copied().flatten() {
            Some(p) if p != bone => {
                let (pr, pt) = compute(p, bones, parents, world);
                let row = |v: [i64; 3], j: usize| -> i64 {
                    (v[0] * i64::from(pr[j])
                        + v[1] * i64::from(pr[3 + j])
                        + v[2] * i64::from(pr[6 + j]))
                        >> 12
                };
                let r: [i32; 9] = std::array::from_fn(|k| {
                    let (i, j) = (k / 3, k % 3);
                    let v = [0, 1, 2].map(|c| i64::from(local_r[i * 3 + c]));
                    row(v, j) as i32
                });
                let t: [i32; 3] = std::array::from_fn(|j| {
                    (row(local_t.map(i64::from), j) + i64::from(pt[j])) as i32
                });
                (r, t)
            }
            _ => (local_r, local_t),
        };
        world[bone] = Some(w);
        w
    }
    let mut world = vec![None; bones.len()];
    (0..bones.len())
        .map(|b| compute(b, bones, parents, &mut world))
        .collect()
}
