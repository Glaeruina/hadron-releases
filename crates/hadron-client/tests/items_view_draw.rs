//! Le dessin de l'objet de l'écran Items contre le jeu (EXP-067, partie b) : la simulation
//! rejoue les trois relevés de `items_view.lua` (`assets_common::items_view`), et
//! `hadron_client::item_view` dessine l'objet de chaque tour.
//!
//! 1. Polygones : à chaque relevé de la puce (`#;relevé;N`, lignes `F`, `Y`, `W`), nos
//!    polygones, sommets et textures contre ceux du jeu.
//! 2. Pixels : sur les captures des films (`traces/menus/items/`, `items_unlock/`,
//!    `items_view/motion/`), les pixels couverts par l'objet, hors des cadres 2D, identiques
//!    au jeu.
//!
//! Sans ROM ni relevé, chaque test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::item_view::ItemLook;
use hadron_sim::item_view::ItemScene;

use crate::assets_common::items_view::{FILMS, Tick, replay};
use crate::files::rom;
use crate::polys::{compare, read_game};

/// Le tour dont la puce montre le dessin au relevé de l'image `g` : le dernier dont le guet
/// est à `g − DRAW_LAG` ou avant `[CRA][mesuré EXP-067]`.
const DRAW_LAG: i64 = 2;

/// Le dernier tour commencé à l'image `frame` ou avant.
fn tick_at(ticks: &[Tick], frame: i64) -> Option<&Tick> {
    ticks.iter().rev().find(|t| t.frame <= frame)
}

/// Les objets déjà chargés, par nom.
fn look<'a>(cache: &'a mut BTreeMap<String, ItemLook>, scene: &ItemScene) -> Option<&'a ItemLook> {
    let rom = rom()?;
    let name = scene.model()?.to_owned();
    Some(
        cache
            .entry(name.clone())
            .or_insert_with(|| ItemLook::load(rom, &name).expect("objet")),
    )
}

/// Compare les relevés de la puce d'un film au décalage `lag` : (polygones identiques, du jeu,
/// relevés comparés).
fn judge_polygons(dir: &str, keys: &str, lag: i64, quiet: bool) -> Option<(usize, usize, usize)> {
    let r = replay(dir, keys)?;
    let game = read_game(&r.log);
    let mut cache = BTreeMap::new();
    let (mut same, mut total, mut dumps) = (0, 0, 0);
    for (&g, polys) in &game {
        // La dernière séance commencée avant le relevé.
        let Some(t) = r
            .sessions
            .iter()
            .rev()
            .find(|s| s.first().is_some_and(|t| t.frame <= g - lag))
            .and_then(|s| tick_at(s, g - lag))
        else {
            continue;
        };
        let scene = &t.drawn;
        let mut list = match look(&mut cache, scene) {
            Some(l) => l.draw_list(scene),
            None => continue,
        };
        // Écart sans effet : un polygone sans texture (format 0) garde les coordonnées de
        // texture laissées par la puce (le dernier `TEXCOORD` d'un matériau précédent) ; elles
        // ne servent à rien, nous les laissons à 0. On les efface des deux côtés.
        let untextured = |tex: u32| (tex >> 26) & 7 == 0;
        let mut polys = polys.clone();
        for p in polys.iter_mut().filter(|p| untextured(p.tex)) {
            p.vertices.iter_mut().for_each(|v| v.st = [0, 0]);
        }
        for a in list
            .polygons
            .iter_mut()
            .filter(|a| untextured(a.polygon.tex_param))
        {
            a.vertices.iter_mut().for_each(|v| v.tex = [0, 0]);
        }
        let report = compare(g, &polys, &list);
        dumps += 1;
        if !quiet && report.identical != report.game {
            eprintln!(
                "{dir}, relevé {g} ({:?}) : {} identiques sur {} (nous : {})",
                scene.model(),
                report.identical,
                report.game,
                report.ours
            );
            for e in report.errors.iter().take(4) {
                eprintln!("  {e}");
            }
        }
        same += report.identical;
        total += report.game;
    }
    Some((same, total, dumps))
}

#[test]
fn the_item_polygons_match_the_game() {
    let mut sum = (0, 0, 0);
    for (dir, keys) in FILMS {
        let Some((same, total, dumps)) = judge_polygons(dir, keys, DRAW_LAG, false) else {
            eprintln!("{dir} : relevé ou ROM absent, film sauté.");
            continue;
        };
        eprintln!("{dir} : {dumps} relevés, {same} polygones identiques sur {total}");
        sum = (sum.0 + same, sum.1 + total, sum.2 + dumps);
    }
    if sum.2 == 0 {
        return;
    }
    assert!(sum.1 > 0, "aucun polygone relevé");
    assert_eq!(sum.0, sum.1, "polygones différents du jeu");
}

/// Le témoin : le dessin d'un tour trop tôt, des relevés pendant les animations doivent
/// différer (le juge voit le minutage).
#[test]
fn a_shifted_tour_is_seen_by_the_polygon_judge() {
    let (dir, keys) = FILMS[2];
    let Some((same, total, _)) = judge_polygons(dir, keys, DRAW_LAG + 2, true) else {
        return;
    };
    eprintln!("décalé d'un tour : {same} identiques sur {total}");
    assert!(same < total, "le décalage ne change rien");
}

// --- Les pixels --------------------------------------------------------------------------

/// Les captures de chaque film (une par image, 256 × 384 : haut puis bas), dans l'ordre de
/// [`FILMS`] ; la dernière image jugée (avant B, qui lance le fondu de sortie).
const CAPTURES: [(&str, i64); 3] = [
    ("traces/menus/items", 1699),
    ("traces/menus/items_unlock", 2699),
    ("traces/menus/items_view/motion", 3359),
];

/// La première image jugée : le fondu d'entrée fini (luminosité 0 dès l'image 218,
/// `items.log`).
const FIRST_SHOT: i64 = 230;

/// Une capture de l'image `f` montre le dessin du dernier tour dont le guet est à
/// `f − CAPTURE_LAG` ou avant (`[CRA][mesuré EXP-067]` ; le relevé de la puce à la fin de
/// l'image `g` est photographié à `g + 1`).
const CAPTURE_LAG: i64 = DRAW_LAG + 1;

/// La première capture qui montre sûrement le dessin du tour `t` : `lag` images après son
/// début (ligne `Q`) et après sa fin (ligne `E`, échange des tampons). Un tour allongé par un
/// chargement (l'archive de l'objet) se voit selon le moment de sa fin dans l'image : une ou
/// deux images après elle, ce que le relevé ne dit pas (les guets ne donnent que l'image)
/// `[CRA][mesuré EXP-067]` ; [`shown_early`] donne l'autre cas.
fn shown_from(t: &Tick, lag: i64) -> i64 {
    (t.frame + lag).max(t.swap.map_or(i64::MIN, |e| e + lag))
}

/// La plus tôt où le tour `t` peut se voir (fin de tour juste avant l'échange de la puce).
fn shown_early(t: &Tick, lag: i64) -> i64 {
    (t.frame + lag).max(t.swap.map_or(i64::MIN, |e| e + lag - 1))
}

/// Les lignes de l'écran du bas jugées : sous la plaque du nom (lignes 0 à 29, translucide
/// sur l'objet) et au-dessus de la boîte de texte (lignes 128 à 191) ; mesurées sur les
/// captures (objet présent contre objet absent, `traces/menus/items/00400.png` et `00460.png`).
const ROWS: std::ops::Range<usize> = 30..128;

/// L'écran du bas d'une capture, en RGB.
fn bottom(path: &std::path::Path) -> Option<Vec<[u8; 3]>> {
    let img = image::open(path).ok()?.to_rgb8();
    Some(
        (0..192 * 256)
            .map(|i| img.get_pixel((i % 256) as u32, (192 + i / 256) as u32).0)
            .collect(),
    )
}

/// Le juge des pixels d'un film : (pixels de l'objet identiques, de l'objet, pixels du fond
/// identiques, du fond, images jugées, images à cheval non jugées).
fn judge_pixels(film: usize, lag: i64, quiet: bool) -> Option<[usize; 6]> {
    let (dir, keys) = FILMS[film];
    let (captures, last) = CAPTURES[film];
    let r = replay(dir, keys)?;
    let root = crate::files::repo_root().join(captures);
    let shot = |f: i64| bottom(&root.join(format!("{f:05}.png")));
    // Le dernier tour montré à l'image `f` selon la règle `rule` ([`shown_from`] ou
    // [`shown_early`]).
    let pick = |f: i64, rule: fn(&Tick, i64) -> i64| {
        r.sessions
            .iter()
            .rev()
            .find(|s| s.first().is_some_and(|t| t.frame <= f - lag))
            .and_then(|s| s.iter().rev().find(|t| rule(t, lag) <= f))
    };
    let tick = |f: i64| pick(f, shown_from);
    // Le fond : la première image jugée où l'objet n'est pas dessiné (pendant un changement).
    let empty = (FIRST_SHOT..=last).find(|&f| tick(f).is_some_and(|t| !t.drawn.drawn()))?;
    if !quiet {
        eprintln!("{captures} : fond pris à l'image {empty}");
    }
    let background = shot(empty)?;
    let mut cache = BTreeMap::new();
    let mut renderer = hadron_raster::render::Renderer::new();
    let mut last_tick: Option<(i64, Option<Vec<u32>>)> = None;
    let mut sums = [0usize; 6];
    for f in FIRST_SHOT..=last {
        let Some(t) = tick(f) else { continue };
        // Une image à cheval : un tour allongé dont la fin tombe près de l'échange ; le tour
        // montré dépend d'un instant que le relevé ne voit pas : non jugée (comptée).
        if pick(f, shown_early).map(|e| e.frame) != Some(t.frame) {
            sums[5] += 1;
            continue;
        }
        let Some(game) = shot(f) else { continue };
        // Notre image, refaite seulement quand le tour change.
        if last_tick.as_ref().map(|(q, _)| *q) != Some(t.frame) {
            let pixels = look(&mut cache, &t.drawn)
                .filter(|_| t.drawn.drawn())
                .map(|l| l.render_with(&mut renderer, &t.drawn).image.pixels);
            last_tick = Some((t.frame, pixels));
        }
        let ours = last_tick.as_ref().and_then(|(_, p)| p.as_ref());
        let (mut bad, mut bad_back) = (0, 0);
        for y in ROWS {
            for x in 0..256 {
                let i = y * 256 + x;
                let p = ours.map_or(0, |o| o[i]);
                let alpha = (p >> 24) & 0x1F;
                if alpha == 0 {
                    sums[3] += 1;
                    if game[i] == background[i] {
                        sums[2] += 1;
                    } else {
                        bad_back += 1;
                    }
                } else if alpha == 31 {
                    // Canaux de 6 bits → 8 bits, comme `Image::to_rgba8`.
                    let six = |v: u32| ((v << 2) | (v >> 4)) as u8;
                    let rgb = [six(p & 0x3F), six((p >> 8) & 0x3F), six((p >> 16) & 0x3F)];
                    sums[1] += 1;
                    if game[i] == rgb {
                        sums[0] += 1;
                    } else {
                        bad += 1;
                    }
                }
            }
        }
        sums[4] += 1;
        if bad + bad_back > 0 && !quiet {
            eprintln!(
                "{captures}, image {f} (tour {}, dessiné {}) : objet {bad}, fond {bad_back} pixels différents",
                t.frame,
                t.drawn.drawn()
            );
        }
    }
    Some(sums)
}

#[test]
#[ignore = "lent (≈ 35 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_item_pixels_match_the_captures() {
    let mut total = [0usize; 6];
    for (film, (captures, _)) in CAPTURES.iter().enumerate() {
        let Some(s) = judge_pixels(film, CAPTURE_LAG, false) else {
            eprintln!("{captures} : relevé, captures ou ROM absents, film sauté.");
            continue;
        };
        eprintln!(
            "{} : {} images ({} à cheval sur un chargement, non jugées) ; objet {} pixels identiques sur {} ; fond {} sur {}",
            captures, s[4], s[5], s[0], s[1], s[2], s[3]
        );
        total.iter_mut().zip(s).for_each(|(t, v)| *t += v);
    }
    if total[4] == 0 {
        return;
    }
    assert!(total[1] > 0, "aucun pixel de l'objet jugé");
    assert_eq!(
        (total[0], total[2]),
        (total[1], total[3]),
        "pixels différents du jeu"
    );
}

/// Le témoin des pixels : décalé d'une image, le juge doit voir les changements d'objet.
#[test]
fn a_shifted_frame_is_seen_by_the_pixel_judge() {
    let Some(s) = judge_pixels(0, CAPTURE_LAG + 1, true) else {
        return;
    };
    eprintln!(
        "décalé d'une image : objet {}/{}, fond {}/{}",
        s[0], s[1], s[2], s[3]
    );
    assert!(s[0] < s[1] || s[2] < s[3], "le décalage ne change rien");
}
