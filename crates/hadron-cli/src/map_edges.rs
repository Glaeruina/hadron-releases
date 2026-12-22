//! `hadron map-edges` : les maquettes des côtés de carte prolongés au 16:9 (13.6). Pour chaque
//! carte dont la vue au large montre des colonnes que la DS ne montre jamais, trois images : la
//! carte telle quelle, prolongée selon sa règle (`hadron_assets::edge_rule`), et quadrillée ; et
//! une page de comparaison `index.html`.
//!
//! Le dessin est simplifié (pas le moteur 2D du client) : la feuille `high` par-dessus `low`,
//! par-dessus la mer (son écran n° 7, sans défilement propre), sinon le bleu du fond.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context;
use hadron_assets::{
    EdgePlan, Warp, edge_rule, load_map_grid, load_map_top, map_table, seen_rows, wide_span,
};
use hadron_rom::Rom;

/// La largeur de la vue au large.
const WIDE: i32 = 342;
/// Le fond quand rien n'est dessiné (le bleu des intérieurs, EXP-078).
const BACKDROP: [u8; 3] = [0x21, 0x7B, 0xC6];

pub fn run(rom: &Rom, out: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(out)?;
    // Les passages de chaque image de carte (plusieurs cartes peuvent partager une image).
    let mut warps: BTreeMap<String, Vec<Warp>> = BTreeMap::new();
    for entry in map_table(rom)? {
        (warps.entry(entry.picture().to_owned()).or_default()).extend(entry.warps.clone());
    }
    let (mut ruled, mut untouched) = (String::new(), String::new());
    let mut count = 0;
    // Débogage : `HADRON_EDGE_ONLY=<carte>` ne fait que cette carte, sa grille agrandie ×3.
    let only = std::env::var("HADRON_EDGE_ONLY").ok();
    for (name, warps) in &warps {
        if only.as_ref().is_some_and(|o| o != name) {
            continue;
        }
        let (Ok(grid), Ok(top)) = (load_map_grid(rom, name), load_map_top(rom, name, 0)) else {
            continue;
        };
        let [bx0, by0, bx1, by1] = grid.camera_bounds();
        let seen = seen_rows(&grid, warps);
        if only.is_some() {
            for (row, span) in seen.iter().enumerate() {
                eprintln!("ligne {row} : {span:?}");
            }
        }
        // Débogage : `HADRON_EDGE_PAIRS=r0,r1` : les colonnes i < j identiques case pour case
        // (les deux feuilles) sur les lignes [r0, r1) : le motif [i, j) se répète sans couture.
        if let Ok(rows) = std::env::var("HADRON_EDGE_PAIRS") {
            let r: Vec<i32> = rows.split(',').filter_map(|v| v.parse().ok()).collect();
            let cell = |sheet: &[u8], x: i32, y: i32| {
                let (x, y) = (x.rem_euclid(64), y.rem_euclid(64));
                let i = (usize::from(x > 31) + 2 * usize::from(y > 31)) * 0x400
                    + (y as usize % 32) * 32
                    + x as usize % 32;
                u16::from_le_bytes([sheet[2 * i], sheet[2 * i + 1]])
            };
            let column = |x: i32| -> Vec<(u16, u16)> {
                (r[0]..r[1])
                    .map(|y| (cell(&top.picture.high, x, y), cell(&top.picture.low, x, y)))
                    .collect()
            };
            // `HADRON_EDGE_COLUMN=x` : les cases de la colonne x, ligne par ligne (high, low).
            if let Some(x) = std::env::var("HADRON_EDGE_COLUMN")
                .ok()
                .and_then(|v| v.parse().ok())
            {
                for y in r[0]..r[1] {
                    eprintln!(
                        "colonne {x} ligne {y} : high {:04X} low {:04X}",
                        cell(&top.picture.high, x, y),
                        cell(&top.picture.low, x, y)
                    );
                }
            }
            for i in bx0 / 8..bx1 / 8 {
                for j in i + 1..bx1 / 8 {
                    let (ci, cj) = (column(i), column(j));
                    let same = ci.iter().zip(&cj).filter(|(a, b)| a == b).count();
                    if same * 10 >= ci.len() * 7 {
                        eprintln!("paire {i} {j} : {same}/{}", ci.len());
                    }
                }
            }
        }
        // La vue au large reste dans les bornes (assez larges) ou centrée sur elles (étroites) :
        // elle montre du jamais vu si une ligne vue ne couvre pas les bornes, ou si elles sont
        // étroites.
        let spans: Vec<(i32, i32)> = seen
            .iter()
            .flatten()
            .map(|&(a, b)| (a * 8, b * 8))
            .collect();
        let full = spans.iter().all(|&(a, b)| a <= bx0 && b >= bx1);
        if spans.is_empty() || (full && bx1 - bx0 >= WIDE) {
            continue;
        }
        let a = spans.iter().map(|s| s.0).min().unwrap_or(bx0);
        let b = spans.iter().map(|s| s.1).max().unwrap_or(bx1);

        // Les tuiles : celles de l'image, puis celles des cellules à leur première page.
        let mut tiles = top.picture.tiles.clone();
        tiles.resize(0x10000, 0);
        if let Some(cells) = &top.cells {
            cells.upload(&mut tiles, &vec![0; cells.pages.len()]);
        }
        // La région dessinée : les colonnes vues, plus de quoi voir la vue au large de chaque
        // côté (le bord gauche sur une colonne multiple de 8 cases, pour le quadrillage) ; les
        // lignes des bornes.
        // Ce que la vue au large montre de chaque ligne vue ; le reste est grisé.
        let bounds = [bx0, by0, bx1, by1];
        let shown: Vec<Option<(i32, i32)>> = seen
            .iter()
            .map(|row| row.map(|span| wide_span(bounds, span)))
            .collect();
        let left_most = shown.iter().flatten().map(|s| s.0).min().unwrap_or(a);
        let right_most = shown.iter().flatten().map(|s| s.1).max().unwrap_or(b);
        let (x0, x1) = ((left_most - 16).div_euclid(64) * 64, right_most + 16);
        let y0 = by0.div_euclid(64) * 64;
        let rule = edge_rule(name);
        let (mut high, mut low) = (top.picture.high.clone(), top.picture.low.clone());
        let draw = |high: &[u8], low: &[u8], grid_lines: bool| {
            let mut image = Vec::new();
            for y in y0..by1 {
                for x in x0..x1 {
                    // Débogage : `HADRON_EDGE_LAYER=high` ou `low` : une seule feuille.
                    let layer = std::env::var("HADRON_EDGE_LAYER").ok();
                    let (high, low) = match layer.as_deref() {
                        Some("high") => (high, &[0u8; 0x2000][..]),
                        Some("low") => (&[0u8; 0x2000][..], low),
                        _ => (high, low),
                    };
                    let mut rgb = pixel(high, &tiles, &top.picture.palette, x, y)
                        .or_else(|| pixel(low, &tiles, &top.picture.palette, x, y))
                        .or_else(|| sea(&top.sea, x, y))
                        .unwrap_or(BACKDROP);
                    // Grisé : ce que la vue au large ne montre jamais.
                    let visible = shown.get((y / 8) as usize).copied().flatten();
                    if !visible.is_some_and(|(l, r)| (l..r).contains(&x)) {
                        rgb = rgb.map(|c| c / 4 + 24);
                    }
                    // Un pointillé rouge sur les bords de ce que la DS montre, ligne par ligne.
                    let row = seen.get((y / 8) as usize).copied().flatten();
                    if let Some((sa, sb)) = row
                        && (x == sa * 8 - 1 || x == sb * 8)
                        && y % 6 < 3
                    {
                        rgb = [0xFF, 0x20, 0x20];
                    }
                    // Le quadrillage : une ligne par case, jaune toutes les 8 cases.
                    if grid_lines {
                        if x % 64 == 0 || y % 64 == 0 {
                            rgb = [0xFF, 0xE0, 0x00];
                        } else if x % 8 == 0 || y % 8 == 0 {
                            rgb = rgb.map(|c| c / 2 + 64);
                        }
                    }
                    image.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 0xFF]);
                }
            }
            image
        };
        let (w, h) = ((x1 - x0) as u32, (by1 - y0) as u32);
        let save = |label: &str, image: &[u8]| -> anyhow::Result<()> {
            let file = out.join(format!("{name}-{label}.png"));
            image::save_buffer(&file, image, w, h, image::ColorType::Rgba8)
                .with_context(|| format!("impossible d'écrire {}", file.display()))
        };
        save("actuel", &draw(&high, &low, false))?;
        let grille = draw(&high, &low, true);
        // `HADRON_EDGE_CROP=x0,y0,x1,y1` (en cases) : la fenêtre agrandie ×4, quadrillée,
        // actuelle et proposée (`-zoom-*.png`).
        let crop: Option<[i32; 4]> = std::env::var("HADRON_EDGE_CROP").ok().and_then(|c| {
            let v: Vec<i32> = c.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            <[i32; 4]>::try_from(v).ok()
        });
        let zoom = |image: &[u8], label: &str| -> anyhow::Result<()> {
            let Some([cx0, cy0, cx1, cy1]) = crop else {
                return Ok(());
            };
            let (zw, zh) = ((cx1 - cx0) * 32, (cy1 - cy0) * 32);
            let (iw, ih) = (w as i32, h as i32);
            let mut big = Vec::with_capacity((zw * zh * 4) as usize);
            for y in 0..zh {
                for x in 0..zw {
                    let mx = (cx0 * 8 + x / 4 - x0).clamp(0, iw - 1);
                    let my = (cy0 * 8 + y / 4 - y0).clamp(0, ih - 1);
                    let at = ((my * iw + mx) * 4) as usize;
                    big.extend_from_slice(&image[at..at + 4]);
                }
            }
            let file = out.join(format!("{name}-zoom-{label}.png"));
            image::save_buffer(&file, &big, zw as u32, zh as u32, image::ColorType::Rgba8)?;
            Ok(())
        };
        zoom(&grille, "actuel")?;
        save("grille", &grille)?;
        if let Some(rule) = rule {
            let plan = EdgePlan::new(&high, &low, &seen, bounds, rule);
            plan.apply(&mut high, &mut low);
        }
        zoom(&draw(&high, &low, true), "propose")?;
        save("propose", &draw(&high, &low, false))?;
        let card = format!(
            r#"<div class="card" data-name="{name}"><b>{name}</b> <span class="note">bornes {bx0}–{bx1} × {by0}–{by1}, vu {a}–{b} ; image depuis la case ({}, {})</span><br><img src="{name}-actuel.png"></div>"#,
            x0 / 8,
            y0 / 8,
        );
        let list = if rule.is_some() {
            &mut ruled
        } else {
            &mut untouched
        };
        let _ = writeln!(list, "{card}");
        count += 1;
        println!(
            "{name} : image depuis la case ({}, {}), vu {a}..{b}",
            x0 / 8,
            y0 / 8
        );
    }
    let page = PAGE
        .replace("{RULED}", &ruled)
        .replace("{UNTOUCHED}", &untouched);
    std::fs::write(out.join("index.html"), page)?;
    println!("{count} cartes : {}", out.join("index.html").display());
    Ok(())
}

/// Le pixel (x, y) d'une feuille 8 bits (256 couleurs) ; `None` s'il est transparent.
fn pixel(screen: &[u8], tiles: &[u8], palette: &[u16; 256], x: i32, y: i32) -> Option<[u8; 3]> {
    let (x, y) = (x.rem_euclid(512), y.rem_euclid(512));
    let e = entry(screen, x / 8, y / 8, 64);
    let index = usize::from(e & 0x3FF) * 64 + flip_offset(e, x, y, 8);
    let c = *tiles.get(index)?;
    (c != 0).then(|| bgr555(palette[usize::from(c)]))
}

/// Le pixel (x, y) de la mer (4 bits, 16 couleurs ; écran de 256 × 256 qui boucle).
fn sea(sea: &hadron_assets::SeaArt, x: i32, y: i32) -> Option<[u8; 3]> {
    let screen = sea.screens.get(7)?;
    let (x, y) = (x.rem_euclid(256), y.rem_euclid(256));
    let e = entry(screen, x / 8, y / 8, 32);
    let at = usize::from(e & 0x3FF) * 32 + flip_offset(e, x, y, 8) / 2;
    let byte = *sea.tiles.get(at)?;
    let px = if flip_offset(e, x, y, 8).is_multiple_of(2) {
        byte & 0xF
    } else {
        byte >> 4
    };
    (px != 0).then(|| bgr555(sea.palette[usize::from(px)]))
}

/// La case (cx, cy) d'une feuille de `side` cases de côté (blocs de 32 × 32).
fn entry(screen: &[u8], cx: i32, cy: i32, side: i32) -> u16 {
    let block = if side == 64 {
        usize::from(cx > 31) + 2 * usize::from(cy > 31)
    } else {
        0
    };
    let i = block * 0x400 + (cy as usize % 32) * 32 + cx as usize % 32;
    u16::from_le_bytes([screen[2 * i], screen[2 * i + 1]])
}

/// La place du pixel (x, y) dans sa tuile, miroirs de la case `e` appliqués.
fn flip_offset(e: u16, x: i32, y: i32, size: i32) -> usize {
    let (mut px, mut py) = (x % size, y % size);
    if e & 0x400 != 0 {
        px = size - 1 - px;
    }
    if e & 0x800 != 0 {
        py = size - 1 - py;
    }
    (py * size + px) as usize
}

fn bgr555(c: u16) -> [u8; 3] {
    let s = |v: u16| ((v & 31) << 3 | (v & 31) >> 2) as u8;
    [s(c), s(c >> 5), s(c >> 10)]
}

const PAGE: &str = r#"<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8"><title>Maquettes : les côtés des cartes au 16:9</title>
<style>
body { font-family: system-ui, sans-serif; background: #15171c; color: #e6e6e6; margin: 1.5em; }
.bar { position: sticky; top: 0; background: #15171c; padding: .6em 0; z-index: 1; }
button { background: #2c323d; color: #e6e6e6; border: 1px solid #3c4452; border-radius: 6px; padding: .4em .8em; cursor: pointer; }
button.on { background: #4f8cff; border-color: #4f8cff; }
.card { display: inline-block; vertical-align: top; margin: .6em; background: #1f232b; padding: .6em; border-radius: 8px; }
.card img { image-rendering: pixelated; margin-top: .4em; }
.note { color: #9aa3b2; font-size: .85em; }
kbd { background: #2c323d; border: 1px solid #3c4452; border-radius: 4px; padding: 0 .35em; }
</style></head><body>
<h1>Les côtés des cartes au 16:9</h1>
<p>La répétition, carte par carte. Les <span style="color:#ff4040">pointillés rouges</span> marquent, ligne par ligne, le bord de ce que la DS montre en marchant ; ce qui est <b>grisé</b>, la vue 16:9 ne le montre jamais (seul le reste compte). Touches <kbd>1</kbd> actuel, <kbd>2</kbd> proposé, <kbd>3</kbd> quadrillage (une ligne par case de 8 pixels, jaune toutes les 8 cases) ; <kbd>+</kbd> et <kbd>-</kbd> : le zoom.</p>
<div class="bar"><button data-k="0">1 · Actuel</button> <button data-k="1">2 · Proposé</button> <button data-k="2">3 · Quadrillage</button> <span class="note" id="zoom"></span></div>
<h2>Prolongées</h2>
{RULED}
<h2>Laissées telles quelles</h2>
{UNTOUCHED}
<script>
const NAMES = ["actuel", "propose", "grille"];
let zoom = 2;
function show(k) {
  document.querySelectorAll(".card").forEach(c => c.querySelector("img").src = `${c.dataset.name}-${NAMES[k]}.png`);
  document.querySelectorAll("button").forEach(b => b.classList.toggle("on", Number(b.dataset.k) === k));
}
function scale() {
  document.querySelectorAll(".card img").forEach(i => { i.style.width = (i.naturalWidth * zoom) + "px"; });
  document.getElementById("zoom").textContent = `zoom ×${zoom}`;
}
document.querySelectorAll("button").forEach(b => b.onclick = () => show(Number(b.dataset.k)));
document.addEventListener("keydown", e => {
  if (e.key >= "1" && e.key <= "3") show(Number(e.key) - 1);
  if (e.key === "+") { zoom = Math.min(4, zoom + 1); scale(); }
  if (e.key === "-") { zoom = Math.max(1, zoom - 1); scale(); }
});
document.querySelectorAll(".card img").forEach(i => i.onload = scale);
show(1);
</script></body></html>
"#;
