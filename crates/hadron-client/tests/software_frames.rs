//! Notre scène entière dessinée par la puce imitée (`hadron_client::software`), contre le jeu
//! (Phase 9, EXP-038, pas 3g) : la liste des polygones, puis l'image.
//!
//! Image : on rejoue le film des jambes Standard (comme `vertex_colors.rs`). À chaque pas, la
//! scène envoie à notre puce tout ce que le jeu envoie (arène, deux Robos, pièces, ombres), dans
//! le même ordre ; la puce range les polygones, puis notre rastériseur remplit l'image.
//! (a) La liste rangée est comparée à la table des polygones de melonDS (`vertices_film.lua`),
//!     bloc par bloc (un bloc = une suite de polygones aux mêmes réglages), polygone par
//!     polygone : mêmes réglages, mêmes coins (place, place fine, profondeur, w, couleur,
//!     coordonnées de texture, coupe, partage en mémoire). Les adresses des textures sont les
//!     nôtres : on vérifie seulement qu'à chaque adresse du jeu répond toujours la même chez
//!     nous.
//! (b) L'image est comparée à la capture de BizHawk en couleurs de la puce (6 bits par canal),
//!     comme `hadron-raster/tests/raster_trace.rs` : seuls nos pixels 3D comptent (le HUD et le
//!     fond 2D ne sont pas encore imités).
//!
//! Décalages : le relevé de la fin de l'image N montre le pas commencé à N − 2 ou N − 3 ; la
//! capture de l'image N, celui commencé à N − 3 ou N − 4. Le test essaie les deux et garde le
//! meilleur.
//!
//! Images à part (règle pas encore connue, voir `software`) : réacteurs (image de leur
//! animation), `KABE_HIT`. Le décor qui s'efface est compté avec les autres (reproduit).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête. Planches dans `CARGO_TARGET_TMPDIR`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use hadron_assets::Venue;
use hadron_client::film::film_training;
use hadron_client::setup::{Setup, load_fight};
use hadron_client::software::{DrawList, SoftwareScene};
use hadron_difftest::Film;

use crate::polys;

use polys::{Counts, ListReport, Poly, as_poly, compare, read_game};

use crate::files::{repo_root, rom};

const FILM: &str = "traces/shots/leg_leg001.log";
const VERTICES: &str = "traces/shots/leg_leg001_vertices.log";
const SHOTS: &str = "traces/shots/leg_leg001_";

/// Ce qui rend une image impossible à reproduire exactement aujourd'hui (voir `software`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Touched {
    jets: bool,
    kabe: bool,
    fade: bool,
}

impl Touched {
    fn of(list: &[Poly]) -> Self {
        Self {
            // Réacteurs : deux faces, A3I5, lampes 0 et 1, numéro 1 (`011F00C3`).
            jets: list.iter().any(|p| p.attr == 0x011F_00C3),
            // `KABE_HIT` : numéro 0 (`001F00C3`).
            kabe: list.iter().any(|p| p.attr == 0x001F_00C3),
            // Un polygone d'arène (numéro 2) à alpha < 31.
            fade: list
                .iter()
                .any(|p| p.attr >> 24 == 2 && (p.attr >> 16) & 0x1F < 31),
        }
    }

    /// D'après notre liste.
    fn of_ours(list: &DrawList) -> Self {
        Self::of(&list.polygons.iter().map(as_poly).collect::<Vec<_>>())
    }

    /// L'un ou l'autre.
    fn or(self, other: Self) -> Self {
        Self {
            jets: self.jets || other.jets,
            kabe: self.kabe || other.kabe,
            fade: self.fade || other.fade,
        }
    }

    /// Une cause que notre scène ne reproduit pas encore : réacteurs (image de leur
    /// animation) ou `KABE_HIT`. Le décor qui s'efface est reproduit (`software`, choix de
    /// l'objet) : il est noté, mais ne met pas l'image à part.
    fn any(self) -> bool {
        self.jets || self.kabe
    }
}

/// Les statistiques d'une image contre une capture (en couleurs 6 bits).
#[derive(Clone, Copy, Debug, Default)]
struct PixelReport {
    /// Nos pixels 3D (alpha > 0), dont identiques ; nos pixels opaques (alpha 31), dont
    /// identiques ; écarts de 1, 2, 3, 4+ crans sur nos pixels 3D.
    lit: usize,
    lit_same: usize,
    opaque: usize,
    opaque_same: usize,
    by_size: [usize; 4],
    /// Écarts sur nos pixels opaques dont la couleur du jeu **ne peut pas** venir de la 2D : un
    /// pixel de la 2D (couleurs 5 bits) a ses trois canaux de 6 bits pairs dans les captures
    /// (`c5 << 1` : HUD relevé, 0, 34, 40, 62…) `[DS][CONFIRMÉ EXP-038]` pour BizHawk ; un
    /// écart sur un pixel du jeu impair est donc un écart de la 3D (ou d'un mélange 2D / 3D).
    odd: usize,
}

fn pixels(game: &[u8], ours: &[u8]) -> PixelReport {
    let mut r = PixelReport::default();
    for i in 0..256 * 192 {
        let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
        let delta = (0..3)
            .map(|c| (g[c] >> 2).abs_diff(o[c] >> 2))
            .max()
            .unwrap_or(0);
        let alpha = ours[4 * i + 3];
        if alpha != 0 {
            r.lit += 1;
            r.lit_same += usize::from(delta == 0);
            if delta > 0 {
                r.by_size[usize::from(delta.min(4)) - 1] += 1;
            }
        }
        if alpha == 255 {
            r.opaque += 1;
            r.opaque_same += usize::from(delta == 0);
            if delta > 0 && g.iter().any(|c| (c >> 2) & 1 == 1) {
                r.odd += 1;
            }
        }
    }
    r
}

/// Une planche : jeu | nous | écarts (gris : identique ; rouge : écart sur un pixel opaque à
/// nous ; bleu : écart ailleurs, fond 2D ou bord mélangé par la 2D).
fn sheet(game: &[u8], ours: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 3 * 256 * 192 * 4];
    for i in 0..256 * 192 {
        let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
        let delta = (0..3)
            .map(|c| (g[c] >> 2).abs_diff(o[c] >> 2))
            .max()
            .unwrap_or(0);
        let diff = if delta == 0 {
            let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
            [grey; 3]
        } else if ours[4 * i + 3] != 255 {
            [0, 0, 160]
        } else {
            [(96 + u16::from(delta.min(16)) * 159 / 16) as u8, 0, 0]
        };
        let (x, y) = (i % 256, i / 256);
        for (panel, px) in [[g[0], g[1], g[2]], [o[0], o[1], o[2]], diff]
            .iter()
            .enumerate()
        {
            let j = 4 * (y * 768 + panel * 256 + x);
            out[j..j + 3].copy_from_slice(px);
            out[j + 3] = 255;
        }
    }
    out
}

#[test]
fn our_scene_draws_like_the_game() {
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
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let started = Instant::now();
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let load_time = started.elapsed();
    let film = Film::parse(&film_text).expect("film lisible");
    let game = read_game(&vertex_text);

    // Le film rejoué ; à chaque pas, la liste et l'image : image du début du pas → (liste,
    // image RGBA).
    let mut ours: BTreeMap<i64, (DrawList, Vec<u8>)> = BTreeMap::new();
    let (mut list_time, mut render_time, mut worst) =
        (Duration::ZERO, Duration::ZERO, Duration::ZERO);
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
        let t0 = Instant::now();
        let list = scene.draw_list(&training);
        let t1 = Instant::now();
        let image = scene.render(&list).to_rgba8();
        let t2 = Instant::now();
        list_time += t1 - t0;
        render_time += t2 - t1;
        worst = worst.max(t2 - t0);
        ours.insert(i64::from(film.steps[next].frame), (list, image));
        next += 1;
    }
    let steps = ours.len().max(1) as u32;

    // (a) Les listes, relevé par relevé.
    let (mut compared, mut before_film) = (0, 0);
    let (mut game_total, mut ours_total, mut identical_total) = (0, 0, 0);
    let (mut clean_frames, mut clean_identical_frames) = (0, 0);
    let (mut clean_polys, mut clean_same) = (0, 0);
    // Par bloc (nom, attributs hors alpha), dans l'ordre de première apparition.
    let mut by_block: Vec<((String, u32), Counts)> = Vec::new();
    let mut touched_count: BTreeMap<Touched, usize> = BTreeMap::new();
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    let mut extra: BTreeMap<String, usize> = BTreeMap::new();
    let mut errors: Vec<String> = Vec::new();
    let mut map: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    let mut bad_addresses = 0;
    // Pas montré par chaque relevé, et ce qui le touche : image du pas → touché.
    let mut step_touched: BTreeMap<i64, Touched> = BTreeMap::new();
    for (&frame, list) in &game {
        let candidates: Vec<(i64, ListReport)> = [2, 3]
            .iter()
            .filter_map(|d| {
                let (drawn, _) = ours.get(&(frame - d))?;
                Some((frame - d, compare(frame, list, drawn)))
            })
            .collect();
        let Some((step, report)) = candidates.into_iter().max_by_key(|(_, r)| r.identical) else {
            before_film += 1;
            continue;
        };
        compared += 1;
        // Ce qui touche ce relevé, d'un côté ou de l'autre (nos réacteurs peuvent être de trop).
        let touched = Touched::of(list).or(Touched::of_ours(&ours[&step].0));
        *touched_count.entry(touched).or_insert(0) += 1;
        step_touched.insert(step, touched);
        game_total += report.game;
        ours_total += report.ours;
        identical_total += report.identical;
        if !touched.any() {
            clean_frames += 1;
            clean_polys += report.game;
            clean_same += report.identical;
            clean_identical_frames +=
                usize::from(report.identical == report.game && report.game == report.ours);
        }
        for (name, attr, g, o, same) in &report.blocks {
            let key = (name.clone(), *attr);
            let at = match by_block.iter().position(|(k, _)| *k == key) {
                Some(at) => at,
                None => {
                    by_block.push((key, (0, 0, 0)));
                    by_block.len() - 1
                }
            };
            let e = &mut by_block[at].1;
            e.0 += g;
            e.1 += o;
            e.2 += same;
        }
        for m in report.missing {
            *missing.entry(m).or_insert(0) += 1;
        }
        for x in report.extra {
            *extra.entry(x).or_insert(0) += 1;
        }
        for (g, o) in report.addresses {
            if *map.entry(g).or_insert(o) != o {
                bad_addresses += 1;
            }
        }
        if !touched.any() {
            for e in report.errors {
                if errors.len() < 12 {
                    errors.push(e);
                }
            }
        }
    }
    eprintln!(
        "(a) {} relevés ({before_film} d'avant le film), {compared} comparés : {identical_total} \
         polygones identiques sur {game_total} du jeu ({ours_total} chez nous)",
        game.len()
    );
    eprintln!(
        "    relevés sans réacteurs ni KABE_HIT : {clean_frames}, dont \
         {clean_identical_frames} entièrement identiques ({clean_same} / {clean_polys} polygones)"
    );
    eprintln!("    relevés par cause : {touched_count:?}");
    eprintln!("    blocs (nom, attributs hors alpha : jeu, nous, identiques) :");
    for ((name, attr), (g, o, s)) in &by_block {
        eprintln!("      {name:<28} {attr:08X} : {g:>6} {o:>6} {s:>6}");
    }
    eprintln!("    blocs du jeu sans pareil chez nous : {missing:?}");
    eprintln!("    blocs à nous sans pareil dans le jeu : {extra:?}");
    eprintln!(
        "    adresses de texture : {} paires, {bad_addresses} contradictions",
        map.len()
    );
    for e in &errors {
        eprintln!("    {e}");
    }

    // (b) Les images : pour chaque pas, la capture F + 3 ou F + 4 la plus proche.
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (mut shots, mut clean, mut clean_exact, mut clean_no_odd) = (0, 0, 0, 0);
    let mut total = PixelReport::default();
    let mut clean_total = PixelReport::default();
    let mut histogram = [0usize; 5];
    let mut worst_frames: Vec<(usize, i64, i64)> = Vec::new();
    let mut odd_steps: Vec<(i64, i64, usize)> = Vec::new();
    let mut by_cause: BTreeMap<Touched, Counts> = BTreeMap::new();
    for (&step, (_, image)) in &ours {
        let best = [3, 4]
            .iter()
            .filter_map(|d| {
                let path = root.join(format!("{SHOTS}{}.png", step + d));
                let shot = image::open(&path).ok()?.to_rgba8().into_raw();
                let r = pixels(&shot, image);
                Some((r, step + d, shot))
            })
            .max_by_key(|(r, _, _)| r.opaque_same);
        let Some((r, shot_frame, shot)) = best else {
            continue;
        };
        shots += 1;
        let add = |t: &mut PixelReport| {
            t.lit += r.lit;
            t.lit_same += r.lit_same;
            t.opaque += r.opaque;
            t.opaque_same += r.opaque_same;
            t.odd += r.odd;
            for k in 0..4 {
                t.by_size[k] += r.by_size[k];
            }
        };
        add(&mut total);
        // Un pas qu'aucun relevé ne montre (le jeu relève une image sur deux) : d'après notre
        // seule liste.
        let touched = step_touched
            .get(&step)
            .copied()
            .unwrap_or_else(|| Touched::of_ours(&ours[&step].0));
        let diff = r.opaque - r.opaque_same;
        if touched.any() {
            let e = by_cause.entry(touched).or_insert((0, 0, 0));
            e.0 += 1;
            e.1 += diff;
            e.2 += r.odd;
        } else {
            clean += 1;
            add(&mut clean_total);
            clean_exact += usize::from(diff == 0);
            clean_no_odd += usize::from(r.odd == 0);
            if r.odd > 0 {
                odd_steps.push((step, shot_frame, r.odd));
            }
            let bucket = match diff {
                0 => 0,
                1..=50 => 1,
                51..=200 => 2,
                201..=1000 => 3,
                _ => 4,
            };
            histogram[bucket] += 1;
            worst_frames.push((diff, step, shot_frame));
        }
        if step % 20 == 0 || touched.any() && step % 4 == 0 {
            let path = out.join(format!("software-{step}-{shot_frame}.png"));
            image::save_buffer(
                &path,
                &sheet(&shot, image),
                768,
                192,
                image::ExtendedColorType::Rgba8,
            )
            .expect("planche");
        }
    }
    worst_frames.sort_unstable_by(|a, b| b.cmp(a));
    for &(_, step, shot_frame) in worst_frames.iter().take(3) {
        let (_, image) = &ours[&step];
        let shot = image::open(root.join(format!("{SHOTS}{shot_frame}.png")))
            .expect("capture")
            .to_rgba8()
            .into_raw();
        let path = out.join(format!("software-pire-{step}-{shot_frame}.png"));
        image::save_buffer(
            &path,
            &sheet(&shot, image),
            768,
            192,
            image::ExtendedColorType::Rgba8,
        )
        .expect("planche");
    }
    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    eprintln!(
        "(b) {shots} pas comparés à leur capture : pixels 3D {} / {} identiques ({:.2} %), \
         opaques {} / {} ({:.2} %), écarts de 1, 2, 3, 4+ crans : {:?}",
        total.lit_same,
        total.lit,
        pct(total.lit_same, total.lit),
        total.opaque_same,
        total.opaque,
        pct(total.opaque_same, total.opaque),
        total.by_size
    );
    eprintln!(
        "    pas propres : {clean} ; opaques {} / {} ({:.3} %) ; {clean_exact} sans aucun écart \
         opaque ; écarts opaques par pas (0, 1–50, 51–200, 201–1000, plus) : {histogram:?}",
        clean_total.opaque_same,
        clean_total.opaque,
        pct(clean_total.opaque_same, clean_total.opaque)
    );
    eprintln!(
        "    écarts opaques sur un pixel du jeu impair (pas de la 2D) : {} en tout, {} sur les \
         pas propres ; pas propres sans aucun : {clean_no_odd} / {clean} ; pas propres qui en \
         ont (pas, capture, écarts) : {odd_steps:?}",
        total.odd, clean_total.odd
    );
    eprintln!(
        "    pas touchés, par cause (pas, écarts opaques, dont sur un pixel impair) : {by_cause:?}"
    );
    eprintln!(
        "    pires pas propres (écarts opaques, pas, capture) : {:?}",
        &worst_frames[..worst_frames.len().min(8)]
    );
    eprintln!("    planches : {}", out.display());
    eprintln!(
        "durée : chargement {load_time:?} ; par image, liste {:?}, dessin {:?}, pire {worst:?} \
         (profil {})",
        list_time / steps,
        render_time / steps,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );

    assert!(compared > 0, "aucun relevé comparé");
    assert!(shots > 0, "aucune capture comparée");
    // Hors réacteurs et `KABE_HIT` : la liste du jeu, au polygone près, et aucun
    // écart de la 3D à l'écran (les seuls écarts restants viennent de la 2D : HUD, fond).
    assert_eq!(clean_identical_frames, clean_frames, "listes différentes");
    assert_eq!(clean_total.odd, 0, "écarts de la 3D sur des pas propres");
    assert_eq!(bad_addresses, 0, "adresses de texture contradictoires");
}
