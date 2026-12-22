//! EXP-075 (13.5, l'image) : ce que contient la liste des polygones que notre puce imitée range
//! à chaque image, avant que le rastériseur la remplisse.
//!
//! Image : avant de confier le dessin à un second peintre (la carte graphique, pour la haute
//! définition ; ou d'inventer des images entre deux tours, pour 60, 90 ou 120 images par
//! seconde), on ouvre le carnet de commandes du premier et on fait l'inventaire. Rien n'est
//! changé : on lit les listes du film des jambes Standard (`leg_leg001`, celui de
//! `software_frames`), à chaque pas.
//!
//! Quatre questions :
//! 1. le contenu : quels réglages de la puce CRA emploie (modes, formats de texture,
//!    transparences, ombres, numéros), donc ce qu'un second peintre doit savoir faire ;
//! 2. la précision : chaque coin garde-t-il sa position avant la pose à l'écran (la matrice de
//!    découpe, en entiers pleins), celle qu'il faut pour dessiner plus fin que 256 × 192 ;
//! 3. la stabilité : d'un pas au suivant, combien de polygones se retrouvent (même bloc, même
//!    rang dans le bloc, mêmes réglages, même nombre de coins) : la condition des images
//!    intermédiaires ;
//! 4. le coût : le temps du rastériseur logiciel par image.
//!
//! `--nocapture` montre le rapport. Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hadron_assets::Venue;
use hadron_client::film::film_training;
use hadron_client::setup::{Setup, load_fight};
use hadron_client::software::{DrawList, SoftwareScene};
use hadron_difftest::Film;
use hadron_raster::render::Image;

use crate::files::{repo_root, rom};

const FILM: &str = "traces/shots/leg_leg001.log";

/// Le nom d'un bloc sans le numéro de pas ni ce qui change d'une image à l'autre : son
/// étiquette entière (« qui modèle morceau matériau »).
type Key = (String, usize);

/// Les polygones d'une liste rangés par bloc : (étiquette, rang de cette étiquette dans la
/// liste) → (réglages, nombre de coins) de chaque polygone, dans l'ordre.
fn by_block(list: &DrawList) -> BTreeMap<Key, Vec<(u32, u32, usize)>> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for block in &list.blocks {
        let n = seen.entry(block.label.clone()).or_insert(0);
        let polys = list.polygons[block.range.clone()]
            .iter()
            .map(|a| (a.polygon.attr, a.polygon.tex_param, a.vertices.len()))
            .collect();
        out.insert((block.label.clone(), *n), polys);
        *n += 1;
    }
    out
}

/// Le film des jambes Standard rejoué : la scène, puis la liste de chaque pas et le temps du
/// rastériseur (total, pire). `None` sans ROM ou sans relevé.
pub(crate) fn film_lists() -> Option<(SoftwareScene, Vec<DrawList>, Duration, Duration)> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(film_text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return None;
    };
    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film lisible");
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

    // Le film rejoué : la liste de chaque pas, et le temps du rastériseur.
    let mut lists: Vec<DrawList> = Vec::new();
    let (mut render_time, mut worst) = (Duration::ZERO, Duration::ZERO);
    let mut next = 0;
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        let list = scene.draw_list(&training);
        let t = Instant::now();
        let _ = scene.render(&list);
        let spent = t.elapsed();
        render_time += spent;
        worst = worst.max(spent);
        lists.push(list);
        next += 1;
    }
    Some((scene, lists, render_time, worst))
}

#[test]
fn the_polygon_list_holds_what_a_second_painter_needs() {
    let Some((_, lists, render_time, worst)) = film_lists() else {
        return;
    };
    let steps = lists.len();
    assert!(steps > 100, "film trop court : {steps} pas");

    // 1. Le contenu : chaque réglage compté sur tout le film.
    let mut modes = BTreeMap::<u32, usize>::new();
    let mut formats = BTreeMap::<u32, usize>::new();
    let mut alphas = BTreeMap::<u32, usize>::new();
    let mut ids = BTreeMap::<u32, usize>::new();
    let (mut polys, mut translucent, mut shadow_masks, mut shadows) = (0, 0, 0, 0);
    let (mut clipped, mut degenerate, mut lines, mut overflowed) = (0, 0, 0, 0);
    let (mut fog, mut two_sided, mut max_corners) = (0, 0, 0);
    // 2. La précision : la plus grande coordonnée de découpe, et les coins dont la pose à
    // l'écran perd de la précision (plusieurs positions de découpe pour un même pixel).
    let mut max_clip = 0i64;
    for list in &lists {
        overflowed += usize::from(list.overflowed);
        for a in &list.polygons {
            let p = &a.polygon;
            polys += 1;
            *modes.entry((p.attr >> 4) & 3).or_default() += 1;
            *alphas.entry((p.attr >> 16) & 0x1F).or_default() += 1;
            *ids.entry((p.attr >> 24) & 0x3F).or_default() += 1;
            if p.tex_param >> 26 & 7 != 0 {
                *formats.entry(p.tex_param >> 26 & 7).or_default() += 1;
            }
            translucent += usize::from(p.translucent);
            shadow_masks += usize::from(p.shadow_mask);
            shadows += usize::from(p.shadow);
            degenerate += usize::from(p.degenerate);
            lines += usize::from(a.line);
            fog += usize::from(p.attr & 0x8000 != 0);
            two_sided += usize::from(p.attr & 0xC0 == 0xC0);
            clipped += usize::from(a.vertices.iter().any(|v| v.clipped));
            max_corners = max_corners.max(a.vertices.len());
            for v in &a.vertices {
                let m = v
                    .clip
                    .iter()
                    .map(|c| i64::from(*c).abs())
                    .max()
                    .unwrap_or(0);
                max_clip = max_clip.max(m);
            }
        }
    }

    // 3. La stabilité : chaque pas contre le précédent.
    let (mut matched, mut compared, mut same_shape_steps) = (0usize, 0usize, 0usize);
    let mut lost: BTreeMap<String, usize> = BTreeMap::new();
    // Les causes : un bloc au nombre de polygones changé (faces de dos jetées, polygones
    // coupés au bord ou sortis de l'écran) ; un bloc de même longueur dont des polygones
    // diffèrent (réglages, nombre de coins après la coupe) ; un bloc nouveau.
    let (mut lost_length, mut lost_inside, mut lost_new) = (0usize, 0usize, 0usize);
    for pair in lists.windows(2) {
        let (before, after) = (by_block(&pair[0]), by_block(&pair[1]));
        let mut all_same = before.len() == after.len();
        for (key, now) in &after {
            compared += now.len();
            match before.get(key) {
                Some(was) if was.len() == now.len() => {
                    let same = was.iter().zip(now).filter(|(a, b)| a == b).count();
                    matched += same;
                    all_same &= same == now.len();
                    if same < now.len() {
                        *lost.entry(key.0.clone()).or_default() += now.len() - same;
                    }
                    lost_inside += now.len() - same;
                }
                Some(_) => {
                    all_same = false;
                    *lost.entry(key.0.clone()).or_default() += now.len();
                    lost_length += now.len();
                }
                None => {
                    all_same = false;
                    *lost.entry(key.0.clone()).or_default() += now.len();
                    lost_new += now.len();
                }
            }
        }
        same_shape_steps += usize::from(all_same);
    }

    // 3 bis. Le flux des sommets envoyés, avant les faces jetées et la découpe : chaque bloc
    // envoie-t-il le même nombre de sommets qu'au pas précédent ?
    let sent = |list: &DrawList| -> BTreeMap<Key, usize> {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        (list.blocks.iter())
            .map(|b| {
                let n = seen.entry(b.label.clone()).or_insert(0);
                *n += 1;
                ((b.label.clone(), *n - 1), b.sent.len())
            })
            .collect()
    };
    let (mut sent_same, mut sent_total) = (0usize, 0usize);
    let mut sent_lost: BTreeMap<String, usize> = BTreeMap::new();
    for pair in lists.windows(2) {
        let before = sent(&pair[0]);
        for (key, n) in sent(&pair[1]) {
            sent_total += n;
            if before.get(&key) == Some(&n) {
                sent_same += n;
            } else {
                *sent_lost.entry(key.0).or_default() += n;
            }
        }
    }

    let average = render_time / steps as u32;
    eprintln!(
        "EXP-075 : {steps} pas, {polys} polygones ({} par image en moyenne)",
        polys / steps
    );
    eprintln!("1. modes (0 modulation, 1 decal, 2 toon, 3 ombre) : {modes:?}");
    eprintln!("   formats de texture (0 sans texture omis) : {formats:?}");
    eprintln!("   alphas : {alphas:?}");
    eprintln!("   numéros de polygone : {ids:?}");
    eprintln!(
        "   transparents {translucent}, masques d'ombre {shadow_masks}, ombres {shadows}, \
         brouillard {fog}, deux faces {two_sided}, dégénérés {degenerate}, lignes {lines}, \
         débordements {overflowed}"
    );
    eprintln!(
        "   coupés au bord {clipped} ({:.1} %), coins au plus {max_corners}",
        100.0 * clipped as f64 / polys as f64
    );
    eprintln!(
        "2. plus grande coordonnée de découpe : {max_clip} ({:.1} bits)",
        (max_clip as f64).log2()
    );
    eprintln!(
        "3. polygones retrouvés d'un pas au suivant : {matched} / {compared} ({:.2} %) ; pas \
         identiques en entier : {same_shape_steps} / {}",
        100.0 * matched as f64 / compared as f64,
        steps - 1
    );
    eprintln!(
        "   causes : bloc de longueur changée {lost_length}, polygones changés dans un bloc de \
         même longueur {lost_inside}, bloc nouveau {lost_new}"
    );
    let mut lost: Vec<_> = lost.into_iter().collect();
    lost.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (label, n) in lost.iter().take(12) {
        eprintln!("   perdus : {n:6} {label}");
    }
    eprintln!(
        "3 bis. sommets envoyés retrouvés (même bloc, même nombre) : {sent_same} / \
         {sent_total} ({:.2} %)",
        100.0 * sent_same as f64 / sent_total as f64
    );
    for (label, n) in &sent_lost {
        eprintln!("   perdus : {n:6} {label}");
    }
    eprintln!(
        "4. rastériseur : {:.2} ms par image en moyenne, {:.2} ms au pire",
        average.as_secs_f64() * 1e3,
        worst.as_secs_f64() * 1e3
    );

    // Les constats d'EXP-075, gardés : le flux des sommets envoyés se retrouve d'un pas à
    // l'autre (seuls les réacteurs et `KABE_HIT` vont et viennent) ; CRA n'emploie en combat
    // que la modulation et les ombres (ni decal, ni toon, ni brouillard), deux formats de
    // texture (A3I5 et 256 couleurs), et la mémoire de la puce ne déborde jamais.
    assert!(
        sent_same * 10_000 >= sent_total * 9_990,
        "flux envoyé instable"
    );
    assert!(
        modes.keys().all(|m| [0, 3].contains(m)),
        "modes : {modes:?}"
    );
    assert!(
        formats.keys().all(|f| [1, 4].contains(f)),
        "formats : {formats:?}"
    );
    assert_eq!((fog, overflowed, degenerate), (0, 0, 0));
}

/// Un morceau qui n'envoie aucun sommet, en fin de liste (`sent` = `len..len`), ne fait pas
/// tomber l'image intermédiaire (plantage relevé en combat, M6-c, 2026-12-17).
#[test]
fn an_empty_last_block_does_not_break_the_in_between_list() {
    let list = DrawList {
        blocks: vec![hadron_client::software::Block {
            label: "nous : vide".into(),
            range: 0..0,
            sent: 0..0,
        }],
        ..Default::default()
    };
    assert!(list.between(&list, 0.5).polygons.is_empty());
}

/// 13.5, les images intermédiaires : le carnet de la puce rejoué glissé entre deux pas
/// ([`DrawList::between`]). Aux deux bouts, la liste est celle du pas, polygone pour polygone ;
/// au milieu, l'image est plus proche de chacun des deux pas qu'ils ne le sont l'un de l'autre
/// (en pixels différents, sur tout le film).
#[test]
fn the_in_between_list_slides_from_one_step_to_the_next() {
    let Some((mut scene, lists, ..)) = film_lists() else {
        return;
    };
    let differ = |a: &Image, b: &Image| {
        a.pixels
            .iter()
            .zip(&b.pixels)
            .filter(|(x, y)| x != y)
            .count()
    };
    let (mut apart, mut to_before, mut to_after) = (0usize, 0usize, 0usize);
    for pair in lists.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert_eq!(
            a.between(b, 0.0).polygons,
            a.polygons,
            "t = 0 : le pas d'avant"
        );
        assert_eq!(
            a.between(b, 1.0).polygons,
            b.polygons,
            "t = 1 : le pas suivant"
        );
        let (before, after) = (scene.render(a), scene.render(b));
        let middle = scene.render(&a.between(b, 0.5));
        apart += differ(&before, &after);
        to_before += differ(&middle, &before);
        to_after += differ(&middle, &after);
    }
    eprintln!(
        "images intermédiaires : {} pas ; pixels différents en moyenne : entre deux pas {}, \
         du milieu au pas d'avant {}, au pas suivant {}",
        lists.len(),
        apart / lists.len(),
        to_before / lists.len(),
        to_after / lists.len()
    );
    assert!(
        to_before < apart && to_after < apart,
        "le milieu est entre les deux"
    );
}
