//! La comparaison d'une liste de polygones rangés par notre puce à celle du jeu (table des
//! polygones de melonDS relevée dans BizHawk : lignes `Y` et `W`, format en tête de
//! `tools/bizhawk-lua/gpu3d_read.py`), polygone par polygone. Commune à `software_frames.rs`
//! (EXP-038, pas 3g) et `end_frames.rs` (EXP-041, scène de fin) : chacun l'inclut par
//! `mod polys;`.

#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};

use hadron_client::software::DrawList;
use hadron_raster::assembly::Assembled;

/// Un sommet relevé (ligne `W`, format en tête de `tools/bizhawk-lua/vertex_probe.lua`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corner {
    pub slot: usize,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub w: u32,
    pub color5: [i32; 3],
    pub low: [i32; 3],
    pub final_color: [i32; 3],
    pub st: [i16; 2],
    pub clipped: bool,
    pub clip: [i32; 4],
    pub fine: [u32; 2],
}

/// Un polygone rangé (ligne `Y` et ses sommets), du jeu ou de nous.
#[derive(Clone, Debug, Default)]
pub struct Poly {
    pub attr: u32,
    pub tex: u32,
    pub palette: u32,
    pub count: usize,
    pub translucent: bool,
    pub facing: bool,
    pub line: bool,
    pub w_buffer: bool,
    pub shadow_mask: bool,
    pub shadow: bool,
    pub vertices: Vec<Corner>,
}

impl Poly {
    /// La clé d'un bloc : réglages hors alpha (le décor qui s'efface ne coupe pas son bloc),
    /// adresses comprises (chaque modèle a les siennes).
    fn block_key(&self) -> (u32, u32, u32) {
        (self.attr & !0x001F_0000, self.tex, self.palette)
    }

    /// La clé pour apparier un bloc du jeu à un bloc à nous : sans les adresses.
    fn match_key(&self) -> (u32, u32) {
        (self.attr & !0x001F_0000, self.tex & 0xFFFF_0000)
    }
}

pub fn list<T: std::str::FromStr>(field: &str) -> Vec<T>
where
    T::Err: std::fmt::Debug,
{
    field
        .split(',')
        .map(|v| v.parse().expect("nombre"))
        .collect()
}

pub fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("hexadécimal")
}

/// Les polygones de chaque relevé, dans l'ordre d'envoi (image → polygones).
pub fn read_game(text: &str) -> BTreeMap<i64, Vec<Poly>> {
    let mut frames: BTreeMap<i64, BTreeMap<usize, Poly>> = BTreeMap::new();
    let mut sent_rank: HashMap<(i64, usize), usize> = HashMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "Y" if f.len() > 14 => {
                let frame: i64 = f[1].parse().expect("image");
                let drawn: usize = f[2].parse().expect("rang");
                let sent: usize = f[3].parse().expect("rang d'envoi");
                sent_rank.insert((frame, drawn), sent);
                let flag = |i: usize| f[i] != "0";
                frames.entry(frame).or_default().insert(
                    sent,
                    Poly {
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
            "W" if f.len() > 16 => {
                let frame: i64 = f[1].parse().expect("image");
                let drawn: usize = f[2].parse().expect("rang");
                let low: Vec<i32> = f[10].split(',').map(|v| hex(v) as i32).collect();
                let color5: Vec<i32> = list(f[9]);
                let final_color: Vec<i32> = list(f[11]);
                let clip: Vec<i32> = list(f[15]);
                let fine: Vec<u32> = list(f[16]);
                let corner = Corner {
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
                    .push(corner);
            }
            _ => {}
        }
    }
    frames
        .into_iter()
        .map(|(frame, polys)| (frame, polys.into_values().collect()))
        .collect()
}

/// Notre polygone tel que le relevé l'écrirait.
pub fn as_poly(a: &Assembled) -> Poly {
    let p = &a.polygon;
    Poly {
        attr: p.attr,
        tex: p.tex_param,
        palette: p.tex_palette,
        count: p.vertices.len(),
        translucent: p.translucent,
        facing: p.facing_view,
        line: a.line,
        w_buffer: p.w_buffer,
        shadow_mask: p.shadow_mask,
        shadow: p.shadow,
        vertices: a
            .vertices
            .iter()
            .zip(&p.vertices)
            .map(|(v, d)| Corner {
                slot: v.slot,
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

/// Les blocs d'une liste : suites de polygones à la même [`Poly::block_key`].
pub fn blocks(list: &[Poly]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, p) in list.iter().enumerate() {
        match out.last_mut() {
            Some(r) if list[r.start].block_key() == p.block_key() => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// L'appariement des blocs des deux listes dans l'ordre (plus longue sous-suite commune des
/// [`Poly::match_key`]) : (bloc du jeu, bloc à nous).
pub fn align(a: &[(u32, u32)], b: &[(u32, u32)]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if a[i] == b[j] {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Deux polygones identiques en tout ce que le relevé écrit, hors adresses de texture, les rangs
/// en mémoire comptés depuis le début de leur bloc (`slot0`).
pub fn same(g: &Poly, g0: usize, o: &Poly, o0: usize) -> bool {
    let head = |p: &Poly| {
        (
            p.attr,
            p.tex & 0xFFFF_0000,
            p.count,
            p.translucent,
            p.facing,
            p.line,
            p.w_buffer,
            p.shadow_mask,
            p.shadow,
        )
    };
    head(g) == head(o)
        && g.vertices.len() == o.vertices.len()
        && g.vertices.iter().zip(&o.vertices).all(|(a, b)| {
            Corner {
                slot: a.slot - g0.min(a.slot),
                ..a.clone()
            } == Corner {
                slot: b.slot - o0.min(b.slot),
                ..b.clone()
            }
        })
}

/// Trois compteurs : pour un bloc, polygones du jeu, à nous, identiques ; pour une cause, pas,
/// écarts opaques, écarts sur un pixel impair.
pub type Counts = (usize, usize, usize);

/// Le résultat de la comparaison d'un relevé avec une de nos listes.
#[derive(Default)]
pub struct ListReport {
    pub identical: usize,
    pub game: usize,
    pub ours: usize,
    /// Par bloc apparié : (nom, attr, polygones du jeu, à nous, identiques).
    pub blocks: Vec<(String, u32, usize, usize, usize)>,
    /// Blocs du jeu sans bloc à nous, et l'inverse.
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    /// Les premiers écarts (texte).
    pub errors: Vec<String>,
    /// Adresses du jeu → les nôtres, vues dans ce relevé.
    pub addresses: Vec<((u32, u32), (u32, u32))>,
    /// Par bloc apparié : les mots de texture entiers (`TEXIMAGE_PARAM`, `PLTT_BASE`) du jeu,
    /// puis les nôtres (pour comparer le contenu des textures, `end_frames.rs`).
    pub textures: Vec<((u32, u32), (u32, u32))>,
}

/// Compare la liste du jeu `game` à la nôtre `ours` (avec ses noms de blocs).
pub fn compare(frame: i64, game: &[Poly], ours: &DrawList) -> ListReport {
    let mine: Vec<Poly> = ours.polygons.iter().map(as_poly).collect();
    let label = |i: usize| {
        ours.blocks
            .iter()
            .find(|b| b.range.contains(&i))
            .map_or_else(|| "?".to_owned(), |b| b.label.clone())
    };
    let (gb, ob) = (blocks(game), blocks(&mine));
    let gk: Vec<_> = gb.iter().map(|r| game[r.start].match_key()).collect();
    let ok: Vec<_> = ob.iter().map(|r| mine[r.start].match_key()).collect();
    let pairs = align(&gk, &ok);
    let mut report = ListReport {
        game: game.len(),
        ours: mine.len(),
        ..ListReport::default()
    };
    for (i, r) in gb.iter().enumerate() {
        if !pairs.iter().any(|&(a, _)| a == i) {
            report.missing.push(format!(
                "{:08X}/{:08X} ×{}",
                game[r.start].attr,
                game[r.start].tex,
                r.len()
            ));
        }
    }
    for (j, r) in ob.iter().enumerate() {
        if !pairs.iter().any(|&(_, b)| b == j) {
            report.extra.push(format!(
                "{} {:08X}/{:08X} ×{}",
                label(r.start),
                mine[r.start].attr,
                mine[r.start].tex,
                r.len()
            ));
        }
    }
    for &(i, j) in &pairs {
        let (g, o) = (&gb[i], &ob[j]);
        let g0 = game[g.clone()]
            .iter()
            .flat_map(|p| p.vertices.iter().map(|v| v.slot))
            .min();
        let o0 = mine[o.clone()]
            .iter()
            .flat_map(|p| p.vertices.iter().map(|v| v.slot))
            .min();
        let (g0, o0) = (g0.unwrap_or(0), o0.unwrap_or(0));
        let mut identical = 0;
        for k in 0..g.len().min(o.len()) {
            let (a, b) = (&game[g.start + k], &mine[o.start + k]);
            if same(a, g0, b, o0) {
                identical += 1;
            } else if report.errors.len() < 400 {
                report.errors.push(format!(
                    "image {frame}, {} (polygone {k} du bloc) :\n      jeu  {:08X} {:?}\n      nous {:08X} {:?}",
                    label(o.start + k),
                    a.attr,
                    a.vertices.iter().map(|v| (v.x, v.y, v.z, v.color5, v.st, v.clip)).collect::<Vec<_>>(),
                    b.attr,
                    b.vertices.iter().map(|v| (v.x, v.y, v.z, v.color5, v.st, v.clip)).collect::<Vec<_>>(),
                ));
            }
        }
        report.identical += identical;
        report.addresses.push((
            (game[g.start].tex & 0xFFFF, game[g.start].palette),
            (mine[o.start].tex & 0xFFFF, mine[o.start].palette),
        ));
        report.textures.push((
            (game[g.start].tex, game[g.start].palette),
            (mine[o.start].tex, mine[o.start].palette),
        ));
        // Le nom du bloc : celui de notre premier morceau (sans le numéro du morceau).
        let name = label(o.start);
        let name = name
            .rsplit_once(' ')
            .map_or(name.as_str(), |(m, _)| m)
            .to_owned();
        report.blocks.push((
            name,
            game[g.start].attr & !0x001F_0000,
            g.len(),
            o.len(),
            identical,
        ));
    }
    report
}

/// Diagnostic : pour chaque bloc apparié, son nom (le nôtre) et le cadre (x0, y0, x1, y1) des
/// sommets de ses polygones, dans le jeu et chez nous.
#[allow(clippy::type_complexity)]
pub fn block_boxes(
    game: &[Poly],
    ours: &DrawList,
) -> Vec<(
    String,
    Option<(u32, u32, u32, u32)>,
    Option<(u32, u32, u32, u32)>,
)> {
    let mine: Vec<Poly> = ours.polygons.iter().map(as_poly).collect();
    let (gb, ob) = (blocks(game), blocks(&mine));
    let gk: Vec<_> = gb.iter().map(|r| game[r.start].match_key()).collect();
    let ok: Vec<_> = ob.iter().map(|r| mine[r.start].match_key()).collect();
    let frame = |polys: &[Poly]| {
        polys.iter().flat_map(|p| &p.vertices).fold(None, |f, v| {
            Some(f.map_or(
                (v.x, v.y, v.x, v.y),
                |(a, b, c, d): (u32, u32, u32, u32)| {
                    (a.min(v.x), b.min(v.y), c.max(v.x), d.max(v.y))
                },
            ))
        })
    };
    align(&gk, &ok)
        .into_iter()
        .map(|(i, j)| {
            let label = ours
                .blocks
                .iter()
                .find(|b| b.range.contains(&ob[j].start))
                .map_or_else(|| "?".to_owned(), |b| b.label.clone());
            (
                label,
                frame(&game[gb[i].clone()]),
                frame(&mine[ob[j].clone()]),
            )
        })
        .collect()
}
