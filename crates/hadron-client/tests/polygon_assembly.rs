//! Les polygones de notre Robo tels que la puce les range, au bit près, contre la table des
//! polygones de melonDS relevée dans BizHawk (Phase 9, EXP-038, palier 3).
//!
//! Image : `vertex_colors.rs` a montré que chaque sommet de notre corps arrive au même endroit
//! (position après la matrice de découpe) et avec la même couleur que dans le jeu. Ici, on
//! fait faire à `hadron_raster::assembly` le travail suivant de la puce : on lui envoie les
//! sommets du corps **dans l'ordre des listes d'affichage** (`BEGIN_VTXS`, puis chaque
//! sommet), et il forme les polygones, jette les faces vues de dos, coupe ce qui dépasse et
//! pose tout à l'écran. On compare la liste obtenue à celle du jeu, polygone par polygone, dans
//! l'ordre d'envoi : mêmes polygones (aucun de trop, aucun de moins), mêmes sommets (place,
//! place fine, profondeur, w, couleur, coordonnées de texture, coins coupés), même partage des
//! sommets dans la mémoire de la puce.
//!
//! Le relevé à la fin de l'image N montre le dessin du pas commencé à N − 2 ou N − 3
//! (`vertex_colors.rs`) : le test essaie les deux et garde celui qui retrouve notre corps.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, HashMap};

use hadron_client::film::film_training;
use hadron_client::setup::{Setup, load_fight};
use hadron_difftest::Film;
use hadron_formats::PrimitiveKind;
use hadron_fx::Fx32;
use hadron_fx::geometry::{GeometryEngine, Matrix44};
use hadron_fx::light::{Lamp, Paint, aimed_light_vector, vertex_color};
use hadron_fx::view::{Lens, look_at, perspective_w};
use hadron_raster::assembly::{Assembled, Assembler, Mode};
use hadron_raster::screen::Viewport;

use crate::files::{repo_root, rom};

/// Le film rejoué et son relevé des sommets.
const FILM: &str = "traces/shots/leg_leg001.log";
const VERTICES: &str = "traces/shots/leg_leg001_vertices.log";

/// Les réglages des polygones de notre corps dans le relevé : `POLYGON_ATTR` des Robos hors
/// Fusion (`011F0083`, EXP-038, palier 1), texture et palette de `SP_07` dans la mémoire vidéo
/// (`TEXIMAGE_PARAM` `11231280`, `PLTT_BASE` `0305`, relevés : la suite d'envoi de notre corps).
const ROBO_ATTR: u32 = 0x011F_0083;
const BODY_TEX: u32 = 0x1123_1280;
const BODY_PALETTE: u32 = 0x0305;

/// Un sommet relevé (ligne `W`, format en tête de `tools/bizhawk-lua/vertex_probe.lua`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct GameVertex {
    slot: usize,
    x: u32,
    y: u32,
    z: u32,
    w: u32,
    color5: [i32; 3],
    low: [i32; 3],
    final_color: [i32; 3],
    st: [i16; 2],
    clipped: bool,
    clip: [i32; 4],
    fine: [u32; 2],
}

/// Un polygone relevé (ligne `Y`) et ses sommets.
#[derive(Clone, Debug, Default)]
struct GamePolygon {
    attr: u32,
    tex: u32,
    palette: u32,
    count: usize,
    translucent: bool,
    facing: bool,
    line: bool,
    w_buffer: bool,
    shadow_mask: bool,
    shadow: bool,
    vertices: Vec<GameVertex>,
}

/// Une liste de nombres séparés par des virgules.
fn list<T: std::str::FromStr>(field: &str) -> Vec<T>
where
    T::Err: std::fmt::Debug,
{
    field
        .split(',')
        .map(|v| v.parse().expect("nombre"))
        .collect()
}

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("hexadécimal")
}

/// Les polygones de chaque relevé, dans l'ordre d'envoi (image → rang d'envoi → polygone).
fn read_game(text: &str) -> BTreeMap<i64, BTreeMap<usize, GamePolygon>> {
    let mut frames: BTreeMap<i64, BTreeMap<usize, GamePolygon>> = BTreeMap::new();
    // Les lignes W donnent le rang dans la liste dessinée ; la ligne Y fait le lien.
    let mut sent_rank: HashMap<(i64, usize), usize> = HashMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // Y;image;rang dessiné;rang d'envoi;banc;POLYGON_ATTR;TEXIMAGE_PARAM;PLTT_BASE;
            // nb de sommets;translucide;face vue;type;tampon W;masque d'ombre;ombre
            "Y" if f.len() > 14 => {
                let frame: i64 = f[1].parse().expect("image");
                let drawn: usize = f[2].parse().expect("rang");
                let sent: usize = f[3].parse().expect("rang d'envoi");
                sent_rank.insert((frame, drawn), sent);
                let flag = |i: usize| f[i] != "0";
                frames.entry(frame).or_default().insert(
                    sent,
                    GamePolygon {
                        attr: hex(f[5]),
                        tex: hex(f[6]),
                        palette: hex(f[7]),
                        count: f[8].parse().expect("sommets"),
                        translucent: flag(9),
                        facing: flag(10),
                        line: flag(11),
                        w_buffer: flag(12),
                        shadow_mask: flag(13),
                        shadow: flag(14),
                        vertices: Vec::new(),
                    },
                );
            }
            // W;image;rang dessiné;n°;rang dans la table;x;y;Z;W;couleur 5 bits;bits bas;
            // FinalColor;s;t;coupé;découpe x,y,z,w;position fine x,y
            "W" if f.len() > 16 => {
                let frame: i64 = f[1].parse().expect("image");
                let drawn: usize = f[2].parse().expect("rang");
                let low: Vec<i32> = f[10].split(',').map(|v| hex(v) as i32).collect();
                let color5: Vec<i32> = list(f[9]);
                let final_color: Vec<i32> = list(f[11]);
                let clip: Vec<i32> = list(f[15]);
                let fine: Vec<u32> = list(f[16]);
                let vertex = GameVertex {
                    slot: f[4].parse().expect("rang dans la table"),
                    x: f[5].parse().expect("x"),
                    y: f[6].parse().expect("y"),
                    z: f[7].parse().expect("z"),
                    w: f[8].parse().expect("w"),
                    color5: [color5[0], color5[1], color5[2]],
                    low: [low[0], low[1], low[2]],
                    final_color: [final_color[0], final_color[1], final_color[2]],
                    st: [f[12].parse().expect("s"), f[13].parse().expect("t")],
                    clipped: f[14] != "0",
                    clip: [clip[0], clip[1], clip[2], clip[3]],
                    fine: [fine[0], fine[1]],
                };
                let sent = sent_rank[&(frame, drawn)];
                frames
                    .get_mut(&frame)
                    .and_then(|p| p.get_mut(&sent))
                    .expect("polygone de la ligne W")
                    .vertices
                    .push(vertex);
            }
            _ => {}
        }
    }
    frames
}

/// Le mode de `BEGIN_VTXS` d'une suite de sommets du modèle.
fn mode(kind: PrimitiveKind) -> Mode {
    match kind {
        PrimitiveKind::Triangles => Mode::Triangles,
        PrimitiveKind::Quads => Mode::Quads,
        PrimitiveKind::TriangleStrip => Mode::TriangleStrip,
        PrimitiveKind::QuadStrip => Mode::QuadStrip,
    }
}

/// Notre polygone tel que le relevé l'écrirait (`slot` compté depuis `slot0`).
fn as_game(ours: &Assembled, slot0: usize) -> GamePolygon {
    let p = &ours.polygon;
    GamePolygon {
        attr: p.attr,
        tex: p.tex_param,
        palette: p.tex_palette,
        count: p.vertices.len(),
        translucent: p.translucent,
        facing: p.facing_view,
        line: ours.line,
        w_buffer: p.w_buffer,
        shadow_mask: p.shadow_mask,
        shadow: p.shadow,
        vertices: ours
            .vertices
            .iter()
            .zip(&p.vertices)
            .map(|(v, d)| GameVertex {
                slot: v.slot + slot0,
                x: v.screen.x,
                y: v.screen.y,
                z: d.z as u32,
                w: d.w as u32,
                color5: v.color5(),
                low: v.color.map(|c| c & 0xFFF),
                final_color: d.color,
                st: v.tex,
                clipped: v.clipped,
                clip: v.clip,
                fine: v.screen.fine,
            })
            .collect(),
    }
}

/// Les deux polygones sont-ils identiques en tout ce que le relevé écrit ?
fn same(a: &GamePolygon, b: &GamePolygon) -> bool {
    (
        a.attr,
        a.tex,
        a.palette,
        a.count,
        a.translucent,
        a.facing,
        a.line,
        a.w_buffer,
        a.shadow_mask,
        a.shadow,
    ) == (
        b.attr,
        b.tex,
        b.palette,
        b.count,
        b.translucent,
        b.facing,
        b.line,
        b.w_buffer,
        b.shadow_mask,
        b.shadow,
    ) && a.vertices == b.vertices
}

/// La clé d'un polygone pour le retrouver : les positions après découpe de ses sommets.
fn clip_key(p: &GamePolygon) -> Vec<[i32; 4]> {
    p.vertices.iter().map(|v| v.clip).collect()
}

#[test]
fn robo_polygons_match_the_game() {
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

    // Le corps, ses lampes, sa peinture, la projection : comme `vertex_colors.rs`.
    let model_path = hadron_assets::body_model_path(rom, &setup.loadout.body).expect("modèle");
    let model = hadron_formats::read_models(&hadron_assets::plain_file(rom, &model_path).unwrap())
        .unwrap()
        .remove(0);
    let stage_lamps = hadron_assets::load_stage_lamps(rom, &setup.arena).expect("lampes");
    let lamps: [Lamp; 4] = std::array::from_fn(|i| {
        let l = stage_lamps[i];
        let word = aimed_light_vector(i as u8, hadron_fx::Vec3::from_raw(l.direction));
        Lamp::new(word, &Matrix44::IDENTITY, l.color.map(|c| c as u8))
    });
    let paint = Paint::from_words(0x3DEF_E739, 0);
    let no_table = [0u8; 128];
    let lens = Lens {
        sin: Fx32::from_raw(1380),
        cos: Fx32::from_raw(3857),
        aspect: Fx32::from_raw(5461),
        near: Fx32::from_raw(4096),
        far: Fx32::from_int(1100),
    };
    let projection = perspective_w(&lens, Fx32::ONE);

    // Le film rejoué ; à chaque pas, le corps envoyé à l'assembleur dans l'ordre des listes
    // d'affichage : image du début du pas → polygones rangés.
    let mut ours: BTreeMap<i64, Vec<Assembled>> = BTreeMap::new();
    // Faces formées par les listes d'affichage, sur tous les pas (rangées ou jetées).
    let mut formed = 0;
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
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&projection);
        let up = hadron_fx::Vec3::from_raw([0, 4096, 0]);
        view.mult_4x3(&look_at(training.camera.eye, up, training.camera.target));
        let poser = training.poser.as_ref().expect("pose");
        if let Some(drawn) = poser.draw_matrices(&training.animator, &training.mover) {
            // Les réglages des Robos : posés avant le premier BEGIN_VTXS du corps ; tampon W
            // (`FlushAttributes` = 3 dans CRA), écran entier.
            let mut chip = Assembler::new(Viewport::full());
            chip.polygon_attr = ROBO_ATTR;
            chip.tex_param = BODY_TEX;
            chip.tex_palette = BODY_PALETTE;
            chip.w_buffer = true;
            for piece in &drawn {
                let mut clip = view.projection;
                clip.mult_4x4(&piece.position.0);
                for primitive in &model.pieces[usize::from(piece.piece)].primitives {
                    let (triangles, quads) = primitive.face_count();
                    formed += triangles + quads;
                    chip.begin(mode(primitive.kind));
                    for v in &primitive.vertices {
                        let n = v.normal.expect("normale").map(i32::from);
                        let color = vertex_color(n, &piece.vector, 0b11, &lamps, &paint, &no_table);
                        let st = v.texcoord.expect("coordonnées de texture");
                        chip.vertex(clip.transform(v.position), color, st);
                    }
                }
            }
            ours.insert(i64::from(film.steps[next].frame), chip.polygons().to_vec());
        }
        next += 1;
    }

    // La comparaison, relevé par relevé.
    let is_body = |p: &GamePolygon| p.attr == ROBO_ATTR && p.tex == BODY_TEX;
    let (mut frames, mut before_film, mut polys, mut identical, mut vertices) = (0, 0, 0, 0, 0);
    let mut shared = 0;
    let (mut ours_clipped, mut game_clipped) = (0, 0);
    let mut extra_or_missing = 0;
    let mut errors = Vec::new();
    for (&frame, sent) in &game {
        // Le premier relevé montre un pas d'avant le film (début du film à l'image 4433).
        if !ours.contains_key(&(frame - 2)) && !ours.contains_key(&(frame - 3)) {
            before_film += 1;
            continue;
        }
        let list: Vec<&GamePolygon> = sent.values().collect();
        let index: HashMap<Vec<[i32; 4]>, usize> = list
            .iter()
            .enumerate()
            .map(|(i, p)| (clip_key(p), i))
            .collect();
        // Le pas montré : celui dont un polygone tombe exactement sur un polygone du jeu ; le
        // décalage entre nos rangs d'envoi et ceux du jeu en découle.
        let aligned = [2, 3].iter().find_map(|d| {
            let assembled = ours.get(&(frame - d))?;
            assembled.iter().enumerate().find_map(|(j, a)| {
                let key: Vec<[i32; 4]> = a.vertices.iter().map(|v| v.clip).collect();
                let i = *index.get(&key)?;
                i.checked_sub(j).map(|k| (assembled, k))
            })
        });
        let Some((assembled, k)) = aligned else {
            errors.push(format!("image {frame} : notre corps introuvable"));
            continue;
        };
        frames += 1;
        // Aucun polygone de trop ni de moins : la suite du corps dans le jeu a notre longueur,
        // et ses voisins ne sont pas du corps.
        let run = list[k..].iter().take_while(|p| is_body(p)).count();
        let before = k > 0 && is_body(list[k - 1]);
        if run != assembled.len() || before {
            extra_or_missing += 1;
            errors.push(format!(
                "image {frame} : {} polygones chez nous, {run} dans le jeu (avant : {before})",
                assembled.len()
            ));
        }
        game_clipped += list[k..k + run]
            .iter()
            .filter(|p| p.vertices.iter().any(|v| v.clipped))
            .count();
        // Les rangs dans la mémoire des sommets : comptés depuis le premier sommet du corps.
        let slot0 = list[k].vertices.iter().map(|v| v.slot).min().unwrap_or(0);
        for (j, a) in assembled.iter().enumerate() {
            let Some(g) = list.get(k + j) else { break };
            let mine = as_game(a, slot0);
            polys += 1;
            vertices += mine.vertices.len();
            ours_clipped += usize::from(a.vertices.iter().any(|v| v.clipped));
            // Les sommets repris du polygone d'avant (bandes) : même rang en mémoire.
            if j > 0 {
                let previous = &assembled[j - 1].vertices;
                shared += a
                    .vertices
                    .iter()
                    .filter(|v| previous.iter().any(|p| p.slot == v.slot))
                    .count();
            }
            if same(&mine, g) {
                identical += 1;
            } else if errors.len() < 12 {
                errors.push(format!(
                    "image {frame}, polygone {j} :\n    jeu   {g:?}\n    nous  {mine:?}"
                ));
            }
        }
    }
    eprintln!(
        "{} relevés ({before_film} d'avant le film), {frames} où notre corps est retrouvé ; {polys} polygones comparés dans \
         l'ordre d'envoi ({identical} identiques au jeu), {vertices} sommets ({shared} repris du polygone d'avant) ; polygones coupés : \
         {ours_clipped} chez nous, {game_clipped} dans le jeu ; {extra_or_missing} relevés au \
         nombre de polygones différent",
        game.len()
    );
    let kept: usize = ours.values().map(Vec::len).sum();
    let most = ours.values().flatten().map(|a| a.vertices.len()).max();
    let most = most.unwrap_or(0);
    eprintln!(
        "sur les {} pas rejoués : {formed} faces formées, {kept} rangées, {} jetées (envers ou \
         coupées à rien) ; au plus {most} sommets dans un polygone",
        ours.len(),
        formed - kept
    );
    for e in &errors {
        eprintln!("  {e}");
    }
    assert!(polys > 0, "aucun polygone comparé");
    assert_eq!(frames + before_film, game.len(), "relevés sans notre corps");
    assert_eq!(extra_or_missing, 0, "polygones de trop ou de moins");
    assert_eq!(identical, polys, "polygones différents");
}
