//! La couleur de chaque sommet de notre Robo, au bit près, contre la table des sommets de
//! melonDS relevée dans BizHawk (Phase 9, EXP-038, palier 2).
//!
//! Image : pendant que le film des jambes Standard se rejoue, le jeu a noté, une image sur
//! deux, chaque polygone dessiné et la couleur que la lumière a donnée à chacun de ses sommets
//! (`tools/bizhawk-lua/vertices_film.lua`). Nous rejouons le même film ; à chaque relevé, nous
//! prenons notre pose au même pas, la matrice des directions de chaque morceau du corps
//! (`Poser::draw_matrices`), la normale de chaque sommet du modèle, et nous éclairons
//! (`hadron_fx::light`). On retrouve chaque polygone du jeu parmi les faces de notre corps par
//! ses coordonnées de texture, puis on compare les couleurs, sommet par sommet.
//!
//! Le relevé à la fin de l'image N montre le dessin du pas commencé à l'image N − 2 ou N − 3
//! (le dessin d'un pas est à l'écran aux images début + 3 et + 4 ; le relevé de N est l'écran
//! de N + 1) : le test essaie les deux et garde celui qui retrouve le plus de polygones.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::film::film_training;
use hadron_client::setup::{Setup, load_fight};
use hadron_difftest::Film;
use hadron_formats::{Primitive, PrimitiveKind, Vertex};
use hadron_fx::Fx32;
use hadron_fx::geometry::{GeometryEngine, Matrix44};
use hadron_fx::light::{Lamp, Paint, aimed_light_vector, vertex_color};
use hadron_fx::view::{Lens, look_at, perspective_w};

use crate::files::{repo_root, rom};

/// Le film rejoué et son relevé des sommets.
const FILM: &str = "traces/shots/leg_leg001.log";
const VERTICES: &str = "traces/shots/leg_leg001_vertices.log";

/// Les polygones des Robos hors Fusion : lampes 0 et 1, opaques, numéro 1 (`011F0083`,
/// EXP-038, palier 1).
const ROBO_ATTR: &str = "011F0083";

/// Un sommet relevé : coordonnées de texture (12.4), couleur 5 bits, coupé ou non, position
/// après la matrice de découpe.
#[derive(Clone, Copy, Debug)]
struct GameVertex {
    st: [i16; 2],
    color: [u8; 3],
    clipped: bool,
    clip: [i32; 4],
}

/// Les polygones de Robos d'un relevé (image → polygones).
fn read_game(text: &str) -> BTreeMap<i64, Vec<Vec<GameVertex>>> {
    let mut frames: BTreeMap<i64, BTreeMap<i64, (bool, Vec<GameVertex>)>> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // Y;image;rang;…;POLYGON_ATTR (champ 5)
            "Y" if f.len() > 5 => {
                let frame = f[1].parse().expect("image");
                let rank = f[2].parse().expect("rang");
                frames
                    .entry(frame)
                    .or_default()
                    .insert(rank, (f[5] == ROBO_ATTR, Vec::new()));
            }
            // W;image;rang;n°;…;couleur (9);…;s (12);t (13);coupé (14);découpe x,y,z,w (15)
            "W" if f.len() > 15 => {
                let frame: i64 = f[1].parse().expect("image");
                let rank: i64 = f[2].parse().expect("rang");
                let c: Vec<u8> = f[9]
                    .split(',')
                    .map(|v| v.parse().expect("couleur"))
                    .collect();
                let vertex = GameVertex {
                    st: [f[12].parse().expect("s"), f[13].parse().expect("t")],
                    color: [c[0], c[1], c[2]],
                    clipped: f[14] != "0",
                    clip: {
                        let c: Vec<i32> = f[15].split(',').map(|v| v.parse().expect("x")).collect();
                        [c[0], c[1], c[2], c[3]]
                    },
                };
                if let Some((_, list)) = frames.get_mut(&frame).and_then(|p| p.get_mut(&rank)) {
                    list.push(vertex);
                }
            }
            _ => {}
        }
    }
    frames
        .into_iter()
        .map(|(frame, polys)| {
            let robo = polys
                .into_values()
                .filter(|(robo, list)| *robo && list.iter().all(|v| !v.clipped))
                .map(|(_, list)| list)
                .collect();
            (frame, robo)
        })
        .collect()
}

/// Les polygones d'un morceau, tels que la puce les forme : sommets dans l'ordre de la liste
/// (triangles par 3, quadrilatères par 4, bandes de triangles par 3 glissants, bandes de
/// quadrilatères (0, 1, 3, 2) par paires) `[DS][SOURCE GBATEK]`.
fn polygons(primitive: &Primitive) -> Vec<Vec<Vertex>> {
    let v = &primitive.vertices;
    match primitive.kind {
        PrimitiveKind::Triangles => v.as_chunks::<3>().0.iter().map(|c| c.to_vec()).collect(),
        PrimitiveKind::Quads => v.as_chunks::<4>().0.iter().map(|c| c.to_vec()).collect(),
        PrimitiveKind::TriangleStrip => v.windows(3).map(<[Vertex]>::to_vec).collect(),
        PrimitiveKind::QuadStrip => (0..v.len().saturating_sub(2) / 2)
            .map(|k| vec![v[2 * k], v[2 * k + 1], v[2 * k + 3], v[2 * k + 2]])
            .collect(),
    }
}

/// La clé d'un polygone : ses coordonnées de texture, triées.
fn key(st: impl Iterator<Item = [i16; 2]>) -> Vec<[i16; 2]> {
    let mut k: Vec<_> = st.collect();
    k.sort_unstable();
    k
}

#[test]
fn robo_vertex_colors_match_the_game() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let (Ok(film_text), Ok(vertex_text)) = (
        std::fs::read_to_string(root.join(FILM)),
        std::fs::read_to_string(root.join(VERTICES)),
    ) else {
        eprintln!("{FILM} ou {VERTICES} absent : test ignoré.");
        return;
    };
    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let film = Film::parse(&film_text).expect("film lisible");
    let game = read_game(&vertex_text);

    // Le corps de notre Robo : ses morceaux, sommets bruts (normales, coordonnées de texture).
    let model_path = hadron_assets::body_model_path(rom, &setup.loadout.body).expect("modèle");
    let model = hadron_formats::read_models(&hadron_assets::plain_file(rom, &model_path).unwrap())
        .unwrap()
        .remove(0);

    // Les lampes 0 et 1 de l'arène, réglées sous la matrice des directions identité
    // (`GlbFlushP`), et la peinture des Robos en combat (EXP-038, palier 1).
    let stage_lamps = hadron_assets::load_stage_lamps(rom, &setup.arena).expect("lampes");
    let lamps: [Lamp; 4] = std::array::from_fn(|i| {
        let l = stage_lamps[i];
        let word = aimed_light_vector(i as u8, hadron_fx::Vec3::from_raw(l.direction));
        Lamp::new(word, &Matrix44::IDENTITY, l.color.map(|c| c as u8))
    });
    let paint = Paint::from_words(0x3DEF_E739, 0);
    let no_table = [0u8; 128];

    // La projection et la caméra du jeu (`hadron_fx::view`) : l'objectif du combat, le haut
    // (0, 1, 0), l'œil et la cible de notre caméra simulée (EXP-038, palier 3).
    let lens = Lens {
        sin: Fx32::from_raw(1380),
        cos: Fx32::from_raw(3857),
        aspect: Fx32::from_raw(5461),
        near: Fx32::from_raw(4096),
        far: Fx32::from_int(1100),
    };
    let projection = perspective_w(&lens, Fx32::ONE);

    // Le film rejoué, notre corps placé et éclairé à chaque pas : image du début du pas → (clé
    // du polygone → ses sommets : coordonnées de texture, couleur, position après découpe).
    type Lit = BTreeMap<Vec<[i16; 2]>, Vec<Vec<([i16; 2], [u8; 3], [i32; 4])>>>;
    let mut ours: BTreeMap<i64, Lit> = BTreeMap::new();
    let hadron_client::setup::Fight {
        mut actors,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let mut next = 0;
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        // `GlbFlushP` : projection chargée (mode 0), caméra multipliée dedans par la puce.
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&projection);
        let up = hadron_fx::Vec3::from_raw([0, 4096, 0]);
        view.mult_4x3(&look_at(training.camera.eye, up, training.camera.target));
        let poser = training.poser.as_ref().expect("pose");
        if let Some(drawn) = poser.draw_matrices(&training.animator, &training.mover) {
            let mut lit = Lit::new();
            for piece in &drawn {
                // La matrice de découpe du morceau : position × (caméra × projection).
                let mut clip = view.projection;
                clip.mult_4x4(&piece.position.0);
                for primitive in &model.pieces[usize::from(piece.piece)].primitives {
                    for polygon in polygons(primitive) {
                        let placed: Vec<([i16; 2], [u8; 3], [i32; 4])> = polygon
                            .iter()
                            .map(|v| {
                                let n = v.normal.expect("normale").map(i32::from);
                                let c =
                                    vertex_color(n, &piece.vector, 0b11, &lamps, &paint, &no_table);
                                let st = v.texcoord.expect("coordonnées de texture");
                                (st, c, clip.transform(v.position))
                            })
                            .collect();
                        lit.entry(key(placed.iter().map(|c| c.0)))
                            .or_default()
                            .push(placed);
                    }
                }
            }
            ours.insert(i64::from(film.steps[next].frame), lit);
        }
        next += 1;
    }

    // La comparaison, relevé par relevé : chaque polygone du jeu retrouvé par ses coordonnées
    // de texture, puis départagé par la position de ses sommets après découpe.
    let (mut polys, mut same, mut vertices_checked, mut misplaced, mut unmatched) = (0, 0, 0, 0, 0);
    let mut first_errors = Vec::new();
    let mut misplaced_frames: BTreeMap<i64, usize> = BTreeMap::new();
    for (&frame, game_polys) in &game {
        // Le pas dont ce relevé montre le dessin : début à N − 2 ou N − 3 ; on garde celui
        // qui place exactement le plus de polygones.
        let placed_in = |lit: &Lit, polygon: &Vec<GameVertex>| {
            lit.get(&key(polygon.iter().map(|v| v.st)))
                .is_some_and(|faces| {
                    faces.iter().any(|face| {
                        polygon
                            .iter()
                            .all(|v| face.iter().any(|(st, _, c)| *st == v.st && *c == v.clip))
                    })
                })
        };
        let best = [2, 3]
            .iter()
            .filter_map(|d| ours.get(&(frame - d)))
            .max_by_key(|lit| game_polys.iter().filter(|p| placed_in(lit, p)).count());
        let Some(lit) = best else { continue };
        for polygon in game_polys {
            let Some(candidates) = lit.get(&key(polygon.iter().map(|v| v.st))) else {
                unmatched += 1; // l'adversaire, le pistolet, les jambes…
                continue;
            };
            // La face dont chaque sommet tombe exactement à la place du sommet du jeu.
            let found = candidates.iter().find(|face| {
                polygon.iter().all(|v| {
                    face.iter()
                        .any(|(st, _, clip)| *st == v.st && *clip == v.clip)
                })
            });
            let Some(face) = found else {
                misplaced += 1;
                *misplaced_frames.entry(frame).or_insert(0) += 1;
                if first_errors.len() < 10 {
                    let ours: Vec<[i32; 4]> = candidates[0].iter().map(|c| c.2).collect();
                    let game: Vec<[i32; 4]> = polygon.iter().map(|v| v.clip).collect();
                    first_errors.push(format!("image {frame} : place jeu {game:?}, nous {ours:?}"));
                }
                continue;
            };
            polys += 1;
            let mut all = true;
            for v in polygon {
                let ours = face
                    .iter()
                    .find(|(st, _, clip)| *st == v.st && *clip == v.clip);
                let ours = ours.expect("sommet").1;
                vertices_checked += 1;
                if ours != v.color {
                    all = false;
                    if first_errors.len() < 10 {
                        first_errors.push(format!(
                            "image {frame} st {:?} : jeu {:?}, nous {ours:?}",
                            v.st, v.color
                        ));
                    }
                }
            }
            same += usize::from(all);
        }
    }
    eprintln!(
        "{} relevés ; {polys} polygones de notre corps à la même place que le jeu ({same} aux \
         mêmes couleurs), {vertices_checked} sommets ; {misplaced} sans face à la même place, \
         {unmatched} d'autres modèles",
        game.len()
    );
    eprintln!("images aux polygones mal placés : {misplaced_frames:?}");
    for e in &first_errors {
        eprintln!("  {e}");
    }
    assert!(polys > 0, "aucun polygone retrouvé");
    assert_eq!(same, polys, "couleurs différentes");
    assert_eq!(misplaced, 0, "polygones mal placés");
}
