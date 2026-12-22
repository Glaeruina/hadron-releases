//! Amélioration PC (13.6, la carte au 16:9) : les côtés de la carte que la DS ne montre jamais,
//! prolongés avec les tuiles de la carte elle-même.
//!
//! Image : la carte est une mosaïque. Les graphistes n'ont posé de carreaux que là où la caméra
//! de la DS peut aller ; au-delà, du vide (la couleur du fond) ou la mer de dessous. Au 16:9, on
//! voit 43 pixels plus loin : on y continue un motif de la carte (une rangée d'arbres, un
//! chemin, un mur plat), répété vers l'extérieur.
//!
//! Choix du développeur (2026-12-17, sur les maquettes `hadron map-edges`) : la répétition
//! seule ; les intérieurs restent tels quels, sauf les chemins qui mènent dans le vide ; dehors,
//! le sol et la végétation, sans couper un élément (un arbre, une haie entière, ou rien) ni
//! répéter un élément particulier (une grille, un renfoncement, un hublot, une flèche). Ce qui
//! demande l'œil est écrit carte par carte ([`edge_rule`]).
//!
//! Une case de la mosaïque (16 bits) : n° de tuile (bits 0 à 9), miroir horizontal (bit 10),
//! vertical (bit 11), palette (bits 12 à 15) `[DS][SOURCE GBATEK]`. Une feuille de 512 × 512
//! pixels fait 64 × 64 cases, rangées en quatre blocs de 32 × 32 (haut gauche, haut droite, bas
//! gauche, bas droite).

use hadron_sim::adventure::Grid;

use crate::Warp;

/// Un côté de la carte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Un motif choisi à la main : sur les lignes `rows` (en cases, `[début, fin)`), du côté `side`,
/// les colonnes `source` (en cases, de gauche à droite) répétées vers l'extérieur, prises `dy`
/// lignes plus bas (0 : la même ligne). À gauche, la dernière colonne du motif touche le bord
/// vu ; à droite, la première. Le motif fait un nombre entier d'éléments (un arbre entier, une
/// travée de rail) : répété, il ne coupe rien ; ses colonnes peuvent venir des deux bords (la
/// moitié d'un arbre coupé à gauche, l'autre moitié coupée à droite). `source` absent : le motif
/// du bord, sa période cherchée sur ces lignes seulement (un chemin qui sort d'une pièce).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch {
    pub side: Side,
    pub rows: (i32, i32),
    pub source: Option<&'static [i32]>,
    pub dy: i32,
    /// Le nombre de colonnes remplies depuis le bord (toutes : `i32::MAX`). Les motifs
    /// s'appliquent dans l'ordre, le dernier l'emporte : un motif court peut compléter, par-dessus
    /// un autre, un élément coupé au bord.
    pub count: i32,
    /// La feuille visée : les deux, ou seulement `high` (ce qui passe devant : des rayures, un
    /// cadre) ou `low` (le sol).
    pub layer: Layer,
    /// Une diagonale : la source est prise `slope` lignes plus bas par colonne d'écart entre la
    /// case visée et la case recopiée (1 : une rayure qui monte d'une case par case vers la
    /// droite). 0 : tout droit.
    pub slope: i32,
    /// Les lignes `[début, fin)` dans lesquelles la source décalée revient, par leur période (le
    /// motif d'une rayure qui se répète toutes les `fin − début` lignes) ; `None` : aucune.
    pub wrap: Option<(i32, i32)>,
}

/// La feuille que vise un motif.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Both,
    High,
    Low,
}

impl Patch {
    /// Le même motif, pris `dy` lignes plus bas.
    pub const fn below(self, dy: i32) -> Self {
        Patch { dy, ..self }
    }

    /// Le même motif, sur les `count` premières colonnes depuis le bord seulement.
    pub const fn only(self, count: i32) -> Self {
        Patch { count, ..self }
    }

    /// Le même motif, sur la feuille `layer` seulement.
    pub const fn on(self, layer: Layer) -> Self {
        Patch { layer, ..self }
    }

    /// Le même motif, en diagonale (voir [`Patch::slope`]), la source revenant dans les lignes
    /// `wrap` (voir [`Patch::wrap`]).
    pub const fn diagonal(self, slope: i32, wrap: (i32, i32)) -> Self {
        Patch {
            slope,
            wrap: Some(wrap),
            ..self
        }
    }
}

/// Ce qu'on fait des côtés d'une carte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeRule {
    /// Chaque bande de lignes continue le motif de son bord (sa période cherchée de 1 à 8
    /// cases), du côté gauche et / ou droit.
    Auto { left: bool, right: bool },
    /// Seulement ces motifs-là.
    Patches(&'static [Patch]),
}

/// La règle de la carte `map` (le nom de son image) ; `None` : la carte reste telle quelle.
pub fn edge_rule(map: &str) -> Option<EdgeRule> {
    RULES
        .iter()
        .find(|(name, _)| *name == map)
        .map(|(_, rule)| *rule)
}

/// Un motif à gauche, sur les lignes `[r0, r1)` (voir [`Patch`]).
const fn left(r0: i32, r1: i32, source: Option<&'static [i32]>) -> Patch {
    Patch {
        side: Side::Left,
        rows: (r0, r1),
        source,
        dy: 0,
        count: i32::MAX,
        layer: Layer::Both,
        slope: 0,
        wrap: None,
    }
}

/// Un motif à droite, sur les lignes `[r0, r1)` (voir [`Patch`]).
const fn right(r0: i32, r1: i32, source: Option<&'static [i32]>) -> Patch {
    Patch {
        side: Side::Right,
        rows: (r0, r1),
        source,
        dy: 0,
        count: i32::MAX,
        layer: Layer::Both,
        slope: 0,
        wrap: None,
    }
}

const BOTH: EdgeRule = EdgeRule::Auto {
    left: true,
    right: true,
};

/// `park_S` : un sapin entier, sa moitié droite (bord gauche) puis sa moitié gauche (bord droit).
const PARK_PINES: &[i32] = &[4, 5, 6, 33, 34, 35];

/// Les cartes prolongées, et comment.
const RULES: &[(&str, EdgeRule)] = &[
    // La répétition automatique, validée telle quelle par le développeur.
    ("all_map004", BOTH),
    ("all_map005", BOTH),
    ("mainhall_B3", BOTH),
    ("neo_rest", BOTH),
    ("neo_special", BOTH),
    ("pass_B1_C", BOTH),
    ("pass_B1_D", BOTH),
    ("pass_B2_B", BOTH),
    ("pass_B2_D", BOTH),
    ("pass_B3_A1", BOTH),
    // L'arène : le sol, la grille et les panneaux (`low`) par un panneau entier (4 colonnes) ;
    // devant (`high`), les deux lignes blanches du cadre tout droit, les rayures en diagonale
    // (une case plus haut par colonne vers la droite, revenant toutes les 12 lignes, lignes 12 à
    // 35 de la colonne 35), rien sous le cadre (la colonne 30 y est vide).
    (
        "special_2F",
        EdgeRule::Patches(&[
            right(4, 48, Some(&[32, 33, 34, 35])).on(Layer::Low),
            right(4, 7, Some(&[35])).on(Layer::High),
            right(7, 36, Some(&[35]))
                .on(Layer::High)
                .diagonal(1, (12, 36)),
            right(36, 37, Some(&[33])).on(Layer::High),
            right(37, 48, Some(&[30])).on(Layer::High),
        ]),
    ),
    // En pleine jungle : le chemin et les arbres, des deux côtés. À gauche, le bas de la forêt du
    // haut (lignes 8 à 17) sans sa dernière colonne, où le buisson s'arrondit vers la clairière.
    (
        "jungleE1",
        EdgeRule::Patches(&[
            left(0, 8, None),
            left(8, 18, Some(&[0, 1, 2, 3, 4, 5, 6])),
            left(18, 64, None),
            right(0, 64, None),
        ]),
    ),
    // Le sol et les sapins, sans la grille : les sapins sont coupés par les bornes, leur moitié
    // droite au bord gauche (colonnes 4 à 6), leur moitié gauche au bord droit (33 à 35).
    (
        "park_S",
        EdgeRule::Patches(&[
            left(4, 37, Some(PARK_PINES)),
            right(4, 37, Some(PARK_PINES)),
        ]),
    ),
    // Un panneau des ailes (4 colonnes : le mur plat et son voyant, le sol, la bordure), pas la
    // marche où le mur du milieu remonte.
    (
        "s_hall_B3",
        EdgeRule::Patches(&[
            left(6, 30, Some(&[8, 9, 10, 11])),
            right(6, 30, Some(&[36, 37, 38, 39])),
        ]),
    ),
    // Devant la boutique : la haie tout droit, le trottoir et le muret (un bloc blanc toutes les
    // 8 colonnes), et à droite le muret seul (la ligne d'herbe au-dessus porte un pied d'arbre
    // coupé) ; les sapins, que rien ne répète sans les couper, restent hors du prolongement (le
    // vide).
    (
        "sc_A_ground01",
        EdgeRule::Patches(&[
            left(20, 22, Some(&[4, 5, 6, 7])),
            left(22, 27, Some(&[4, 5, 6, 7, 8, 9, 10, 11])),
            right(24, 27, Some(&[32, 33, 34, 35])),
        ]),
    ),
    // Les entrepôts : seulement le couloir qui sort à droite (lignes 23 à 34), sa dernière
    // colonne (43 : un mur plat, sans renfoncement) ; le reste vide.
    (
        "storage_2F",
        EdgeRule::Patches(&[right(23, 35, Some(&[43]))]),
    ),
    (
        "storage_B1",
        EdgeRule::Patches(&[right(23, 35, Some(&[43]))]),
    ),
    // Le bureau du tournoi : à gauche, le tapis de la sortie (coupé net par le bord de la carte)
    // continué par sa colonne du milieu, avec son cadre et la bordure sombre ; à droite, l'alcôve sans l'affiche à flèches (le mur
    // beige de la ligne 26 à sa place) ni l'ombre en diagonale (le sol deux lignes plus bas).
    (
        "tournament_office",
        EdgeRule::Patches(&[
            left(32, 37, Some(&[6])),
            right(24, 27, Some(&[44, 45])),
            right(27, 28, Some(&[44, 45])).below(-1),
            right(28, 29, Some(&[44, 45])).below(-2),
            right(29, 30, Some(&[44, 45])).below(-3),
            right(30, 32, Some(&[44, 45])),
            right(32, 34, Some(&[44, 45])).below(2),
            right(34, 37, Some(&[44, 45])),
        ]),
    ),
    // Le chemin de gauche, qui sort de la salle : le sol, puis sa bordure grise.
    (
        "boss_room_B3",
        EdgeRule::Patches(&[left(36, 42, None), left(42, 43, None)]),
    ),
    (
        "pass_B1_E",
        EdgeRule::Auto {
            left: true,
            right: false,
        },
    ),
];

/// Ce que la DS peut montrer de chaque ligne de cases (64 lignes de 8 pixels) : les colonnes
/// vues `[a, b)`, en cases ; `None` : une ligne jamais montrée.
pub type SeenRows = Vec<Option<(i32, i32)>>;

/// Ce que la DS peut montrer de la carte, ligne par ligne ([`SeenRows`]).
///
/// La caméra suit le personnage (l'écran de 256 × 192 centré sur lui), puis reste dans les bornes
/// de la carte (`Camera::follow`). On cherche où le personnage peut marcher : depuis chaque
/// passage, de case en case (8 pixels), sans traverser un mur (tuiles 1 et 2 de la grille), sans
/// sortir des bornes ; chaque case atteinte ajoute l'écran que la caméra y montre.
// décision : la caméra des scènes (`camera_pan`) peut aller ailleurs que le personnage ; les
// côtés ne sont jugés que sur la marche (ce qu'un joueur voit en se promenant).
pub fn seen_rows(grid: &Grid, warps: &[Warp]) -> SeenRows {
    let [bx0, by0, bx1, by1] = grid.camera_bounds();
    let inside = |x: i32, y: i32| (bx0..bx1).contains(&(x * 8)) && (by0..by1).contains(&(y * 8));
    let open = |x: i32, y: i32| inside(x, y) && !matches!(grid.tile_at(x * 8, y * 8), 1 | 2);
    let mut reached = vec![false; 64 * 64];
    let mut todo: Vec<(i32, i32)> = Vec::new();
    // Les cases de chaque passage (`Warp::x`, `y` : en cases) et leurs voisines (le passage
    // lui-même est souvent un mur).
    for w in warps {
        for dx in -1..=w.width().max(1) {
            for dy in -1..=w.height().max(1) {
                todo.push((w.x() + dx, w.y() + dy));
            }
        }
    }
    let mut cells = Vec::new();
    while let Some((x, y)) = todo.pop() {
        if !open(x, y) || std::mem::replace(&mut reached[(y * 64 + x) as usize], true) {
            continue;
        }
        cells.push((x * 8 + 4, y * 8 + 4));
        todo.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
    }
    if cells.is_empty() {
        // Aucune case atteinte : tout le centre des bornes.
        cells.push(((bx0 + bx1) / 2, (by0 + by1) / 2));
    }
    let mut rows: SeenRows = vec![None; 64];
    for (px, py) in cells {
        // L'écran de la caméra centrée sur la case, borné comme `Camera::follow`.
        let cx = (px - 128).min(bx1 - 256).max(bx0);
        let cy = (py - 96).min(by1 - 192).max(by0);
        let (x0, x1) = (cx.div_euclid(8), ((cx + 256).min(bx1) + 7).div_euclid(8));
        let (y0, y1) = (cy.div_euclid(8), ((cy + 192).min(by1) + 7).div_euclid(8));
        for row in rows
            .iter_mut()
            .take(y1.clamp(0, 64) as usize)
            .skip(y0.max(0) as usize)
        {
            *row = Some(match *row {
                Some((a, b)) => (a.min(x0), b.max(x1)),
                None => (x0, x1),
            });
        }
    }
    rows
}

/// Les recopies à faire dans une feuille : (case visée, case recopiée). Calculées une fois au
/// chargement de la carte, appliquées à chaque image (une porte qui s'ouvre, un décor animé : la
/// recopie suit).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EdgePlan {
    pub moves: Vec<(usize, usize, Layer)>,
}

/// L'index (en cases) de la colonne `x` et de la ligne `y` dans une feuille de 4 blocs.
fn at(x: i32, y: i32) -> usize {
    let (x, y) = (x.rem_euclid(64), y.rem_euclid(64));
    let block = usize::from(x > 31) + 2 * usize::from(y > 31);
    block * 0x400 + (y as usize % 32) * 32 + x as usize % 32
}

fn entry(screen: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([screen[2 * i], screen[2 * i + 1]])
}

/// La largeur de la vue au large (`map_scene::WIDE` du client) et ce qu'elle montre de plus de
/// chaque côté de l'écran du jeu (`WIDE_MARGIN`).
pub const WIDE: i32 = 342;
const WIDE_MARGIN: i32 = 43;

/// Les colonnes (en pixels, `[début, fin)`) que la vue au large peut montrer sur une ligne dont
/// la DS montre les cases `[a, b)`, dans les bornes de caméra `bounds` (`MapScene::wide_window`) :
/// des bornes plus étroites que la vue sont centrées dedans ; sinon, la vue reste dans les bornes,
/// 43 pixels au plus au-delà de ce que la DS montre.
pub fn wide_span(bounds: [i32; 4], (a, b): (i32, i32)) -> (i32, i32) {
    let [bx0, _, bx1, _] = bounds;
    let w = bx1 - bx0;
    if w < WIDE {
        let left = bx0 - (WIDE - w) / 2;
        (left, left + WIDE)
    } else {
        (
            (a * 8 - WIDE_MARGIN).max(bx0),
            (b * 8 + WIDE_MARGIN).min(bx1),
        )
    }
}

/// Combien de cases remplir à gauche et à droite des colonnes vues `[a, b)` d'une ligne : ce que
/// la vue au large en montre ([`wide_span`]), sans jamais écrire dans les colonnes vues (la
/// feuille boucle sur 64 colonnes).
fn margins(bounds: [i32; 4], (a, b): (i32, i32)) -> (i32, i32) {
    let (left, right) = wide_span(bounds, (a, b));
    let cap = (64 - (b - a)) / 2;
    let side = |px: i32| ((px + 7) / 8).clamp(0, cap.max(0));
    (side(a * 8 - left), side(right - b * 8))
}

impl EdgePlan {
    /// Le plan de la règle `rule` pour les feuilles `high` et `low` (octets, 64 × 64 cases), ce
    /// que la DS montre `seen` ([`seen_rows`]), les bornes de la caméra `bounds` : seules les
    /// cases que la vue au large peut montrer sont remplies.
    pub fn new(
        high: &[u8],
        low: &[u8],
        seen: &[Option<(i32, i32)>],
        bounds: [i32; 4],
        rule: EdgeRule,
    ) -> Self {
        let mut plan = EdgePlan::default();
        let pair = |x: i32, y: i32| (entry(high, at(x, y)), entry(low, at(x, y)));
        // Le motif du bord du côté `side`, sur les lignes `[r0, r1)` aux colonnes vues `[a, b)` :
        // sa période la plus courte nette (90 % des cases égales une période plus loin, sur deux
        // périodes), sinon la meilleure.
        let edge_motif = |side: Side, (r0, r1): (i32, i32), (a, b): (i32, i32)| {
            let (start, dir) = match side {
                Side::Left => (a, 1),
                Side::Right => (b - 1, -1),
            };
            let seen_w = b - a;
            let score = |p: i32| {
                let (mut same, mut all) = (0, 0);
                for k in 0..(2 * p).min(seen_w - p) {
                    let x = start + dir * k;
                    for y in r0..r1 {
                        all += 1;
                        same += usize::from(pair(x, y) == pair(x + dir * p, y));
                    }
                }
                if all == 0 {
                    0.0
                } else {
                    same as f64 / all as f64
                }
            };
            let candidates = 1..=8.min(seen_w / 2);
            let p = (candidates.clone().find(|&p| score(p) >= 0.9))
                .or_else(|| {
                    candidates.max_by(|&p, &q| score(p).total_cmp(&score(q)).then(q.cmp(&p)))
                })
                .unwrap_or(1);
            match side {
                Side::Left => (a, a + p),
                Side::Right => (b - p, b),
            }
        };
        // Les bandes de `[r0, r1)` : des lignes de suite aux mêmes colonnes vues.
        let bands = |r0: i32, r1: i32| {
            let end = r1.min(seen.len() as i32);
            let mut out = Vec::new();
            let mut y = r0.max(0);
            while y < end {
                let Some(span) = seen[y as usize] else {
                    y += 1;
                    continue;
                };
                let start = y;
                while y < end && seen[y as usize] == Some(span) {
                    y += 1;
                }
                out.push(((start, y), span));
            }
            out
        };
        // Répète, sur chaque ligne de `rows`, le motif `source` (sinon celui du bord) vers
        // l'extérieur du côté `side`, depuis le bord vu de la ligne.
        let mut patch = |p: &Patch| {
            let side = p.side;
            for (band, (a, b)) in bands(p.rows.0, p.rows.1) {
                let cols: Vec<i32> = match p.source {
                    Some(list) => list.to_vec(),
                    None => {
                        let (c0, c1) = edge_motif(side, band, (a, b));
                        (c0..c1).collect()
                    }
                };
                let w = cols.len() as i32;
                if w == 0 {
                    continue;
                }
                for row in band.0..band.1 {
                    let (ml, mr) = margins(bounds, (a, b));
                    let margin = match side {
                        Side::Left => ml,
                        Side::Right => mr,
                    };
                    for k in 0..margin.min(p.count) {
                        let (to, from) = match side {
                            Side::Left => (a - 1 - k, cols[(w - 1 - k.rem_euclid(w)) as usize]),
                            Side::Right => (b + k, cols[k.rem_euclid(w) as usize]),
                        };
                        let mut from_row = row + p.dy + p.slope * (to - from);
                        if let Some((w0, w1)) = p.wrap {
                            from_row = w0 + (from_row - w0).rem_euclid(w1 - w0);
                        }
                        plan.moves.push((at(to, row), at(from, from_row), p.layer));
                    }
                }
            }
        };
        match rule {
            EdgeRule::Patches(patches) => {
                for p in patches {
                    patch(p);
                }
            }
            EdgeRule::Auto { left, right } => {
                if left {
                    patch(&self::left(0, 64, None));
                }
                if right {
                    patch(&self::right(0, 64, None));
                }
            }
        }
        plan
    }

    /// Applique le plan aux feuilles `high` et `low` (octets) : les cases recopiées sont
    /// toujours dans les colonnes vues, jamais visées ; une case visée deux fois prend la
    /// dernière recopie.
    pub fn apply(&self, high: &mut [u8], low: &mut [u8]) {
        for &(to, from, layer) in &self.moves {
            for (sheet, wanted) in [(&mut *high, Layer::High), (&mut *low, Layer::Low)] {
                if layer == wanted || layer == Layer::Both {
                    let e = entry(sheet, from);
                    sheet[2 * to..2 * to + 2].copy_from_slice(&e.to_le_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une feuille dont la case (x, y) vaut `f(x, y)`.
    fn sheet(f: impl Fn(i32, i32) -> u16) -> Vec<u8> {
        let mut s = vec![0u8; 64 * 64 * 2];
        for y in 0..64 {
            for x in 0..64 {
                s[2 * at(x, y)..2 * at(x, y) + 2].copy_from_slice(&f(x, y).to_le_bytes());
            }
        }
        s
    }

    /// Un motif de période 3 vu de la colonne 10 à 40 : la répétition automatique le continue
    /// de chaque côté sans couture ; les colonnes vues ne changent jamais.
    #[test]
    fn auto_continues_the_pattern_on_both_sides() {
        let seen = |x: i32| (10..40).contains(&x);
        let low = sheet(|x, _| {
            if seen(x) {
                100 + x.rem_euclid(3) as u16
            } else {
                0
            }
        });
        let high = sheet(|_, _| 0);
        let span = vec![Some((10, 40)); 64];
        let (mut out, mut top) = (low.clone(), high.clone());
        EdgePlan::new(&high, &low, &span, [80, 0, 320, 512], BOTH).apply(&mut top, &mut out);
        for x in 4..46 {
            assert_eq!(
                entry(&out, at(x, 5)),
                100 + x.rem_euclid(3) as u16,
                "colonne {x}"
            );
        }
    }

    /// La vue au large : centrée sur des bornes étroites ; dans des bornes larges, rien au-delà
    /// d'elles, donc rien à remplir de ce côté.
    #[test]
    fn only_what_the_wide_view_can_show_is_filled() {
        assert_eq!(wide_span([32, 0, 288, 512], (4, 36)), (-11, 331));
        assert_eq!(wide_span([0, 0, 416, 512], (0, 52)), (0, 416));
        assert_eq!(margins([0, 0, 416, 512], (0, 52)), (0, 0));
        assert_eq!(wide_span([0, 0, 416, 512], (10, 30)), (37, 283));
        assert_eq!(margins([0, 0, 416, 512], (10, 30)), (6, 6));
    }

    /// Un motif choisi : seulement ses lignes et son côté ; le motif répété tel quel, sa
    /// dernière colonne contre le bord (à gauche) ; ailleurs, rien ne change.
    #[test]
    fn a_patch_repeats_its_source_on_its_rows_and_side_only() {
        let low = sheet(|x, y| (x * 64 + y) as u16);
        let high = sheet(|_, _| 0);
        let span = vec![Some((10, 40)); 64];
        const PATCH: &[Patch] = &[Patch {
            side: Side::Left,
            rows: (3, 5),
            source: Some(&[20, 21, 22]),
            dy: 0,
            count: i32::MAX,
            layer: Layer::Both,
            slope: 0,
            wrap: None,
        }];
        let (mut out, mut top) = (low.clone(), high.clone());
        EdgePlan::new(
            &high,
            &low,
            &span,
            [80, 0, 320, 512],
            EdgeRule::Patches(PATCH),
        )
        .apply(&mut top, &mut out);
        let src = |x: i32, y: i32| entry(&low, at(x, y));
        assert_eq!(entry(&out, at(9, 3)), src(22, 3));
        assert_eq!(entry(&out, at(8, 4)), src(21, 4));
        assert_eq!(entry(&out, at(7, 4)), src(20, 4));
        assert_eq!(entry(&out, at(6, 4)), src(22, 4));
        // Une autre ligne, l'autre côté : intacts.
        assert_eq!(entry(&out, at(9, 5)), src(9, 5));
        assert_eq!(entry(&out, at(40, 3)), src(40, 3));
    }
}
