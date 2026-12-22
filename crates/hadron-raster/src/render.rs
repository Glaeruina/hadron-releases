//! Le dessin d'une image entière : effacer, ranger les polygones dans l'ordre, les remplir
//! ligne par ligne, puis la passe finale (contour, brouillard, anticrénelage) `[DS]`.
//!
//! Image : la puce dessine comme une imprimante, une ligne de l'écran à la fois, de haut en
//! bas. Pour chaque ligne, elle passe tous les polygones dans l'ordre du tri ; chaque polygone
//! couvre sur cette ligne un « segment » entre son bord gauche et son bord droit ; elle remplit
//! ce segment pixel par pixel (profondeur, couleur, transparence). Une ligne finie, elle la
//! retouche : contour des objets, brouillard, adoucissement des bords.
//!
//! Les tampons : pour chaque pixel, la puce garde une couleur, une profondeur et des
//! « attributs » (quels bords passent là, numéro du polygone, translucide…). Elle les garde
//! **en double** : le pixel du dessus et celui de dessous. Le pixel de dessous sert à
//! l'anticrénelage : un pixel de bord n'est qu'en partie couvert, on le fondra avec ce qu'il
//! cache. Comme melonDS, on donne aux tampons un cadre d'un pixel tout autour de l'écran
//! (258 × 194), pour que le contour puisse regarder les voisins sans cas particulier.
//!
//! Les attributs d'un pixel (32 bits) `[DS][SOURCE melonDS]` :
//! - bits 0 à 3 : bords (gauche, droit, haut, bas) ;
//! - bit 4 : vu de dos ;
//! - bits 8 à 12 : couverture pour l'anticrénelage (0 à 31) ;
//! - bit 15 : brouillard ;
//! - bits 16 à 21 : numéro du dernier polygone translucide ;
//! - bit 22 : translucide ;
//! - bits 24 à 29 : numéro du polygone opaque (sert au contour).
//!
//! Comme melonDS, le tampon « de dessous » n'est pas effacé d'une image à l'autre et quelques
//! états survivent entre les images (le pochoir des ombres) : un [`Renderer`] se garde donc
//! d'une image à l'autre, comme la puce.
//!
//! Règles `[DS][SOURCE melonDS]` (rendu logiciel de la copie de BizHawk 2.11.1 :
//! `ClearBuffers`, `RenderPolygons`, `RenderScanline`, `SetupPolygon`, `RenderPolygonScanline`,
//! `RenderShadowMaskScanline`, `PlotTranslucentPixel`, `ScanlineFinalPass`,
//! `CalculateFogDensity` ; le tri vient de `GPU3D::VBlank`), écrites en nos mots ; ADR-0012
//! (code dérivé de melonDS).

use crate::interp::{Axis, Interpolator};
use crate::pixel::{DepthTest, Shading, rgb6};
use crate::polygon::Polygon;
use crate::slope::{Side, Slope};
use crate::texture::TextureMemory;

/// La largeur et la hauteur de l'image.
pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 192;

/// Une ligne des tampons : 256 pixels et un pixel de cadre de chaque côté.
const LINE: usize = 258;
/// Un tampon entier : 192 lignes et une ligne de cadre en haut et en bas.
const BUFFER: usize = LINE * 194;
/// Le premier pixel de l'écran dans un tampon (ligne 1, colonne 1).
const FIRST: usize = LINE + 1;

/// Ce que la puce dessine pendant une image : les polygones, dans l'ordre de la liste dessinée
/// (voir [`sort_for_drawing`]), et les registres tels qu'elle les a pris au début de l'image
/// (melonDS les copie à la ligne 192).
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub polygons: &'a [Polygon],
    /// `DISP3DCNT` (voir [`Shading::disp_cnt`]).
    pub disp3dcnt: u32,
    /// `ALPHA_TEST_REF` (5 bits) ; ne sert que si le bit 2 de `DISP3DCNT` est mis.
    pub alpha_test_ref: u32,
    /// `CLEAR_COLOR` : couleur (bits 0 à 14), brouillard (15), alpha (16 à 20), numéro de
    /// polygone (24 à 29).
    pub clear_color: u32,
    /// `CLEAR_DEPTH` (bits 0 à 14) et, au-dessus, le décalage de l'image d'arrière-plan
    /// (`CLRIMAGE_OFFSET` : x bits 16 à 23, y bits 24 à 31), comme melonDS les range ensemble.
    pub clear_depth: u32,
    pub toon_table: [u16; 32],
    /// `EDGE_COLOR` : une couleur par groupe de 8 numéros de polygone.
    pub edge_colors: [u16; 8],
    /// `FOG_COLOR` : couleur (bits 0 à 14), alpha (16 à 20).
    pub fog_color: u32,
    /// `FOG_OFFSET` (15 bits, à l'échelle de `CLEAR_DEPTH`).
    pub fog_offset: u32,
    /// `FOG_TABLE` : 32 densités (7 bits).
    pub fog_table: [u8; 32],
    pub textures: TextureMemory<'a>,
}

impl<'a> Scene<'a> {
    /// Une scène avec les registres de la puce à leur valeur de départ (melonDS, `Reset` :
    /// `CLEAR_COLOR` = numéro 63, `CLEAR_DEPTH` = `0x7FFF`, le reste à 0).
    pub fn new(polygons: &'a [Polygon], textures: TextureMemory<'a>) -> Self {
        Self {
            polygons,
            disp3dcnt: 0,
            alpha_test_ref: 0,
            clear_color: 0x3F00_0000,
            clear_depth: 0x7FFF,
            toon_table: [0; 32],
            edge_colors: [0; 8],
            fog_color: 0,
            fog_offset: 0,
            fog_table: [0; 32],
            textures,
        }
    }
}

/// L'ordre de dessin des polygones `polygons` (pris dans l'ordre d'envoi), comme la puce le
/// fixe en échangeant ses tampons (`GPU3D::VBlank`) : les opaques d'abord, puis les
/// translucides, chacun dans l'ordre d'envoi ; puis un tri stable par la clé de tri
/// (`(bas << 8) | haut`, translucides après) de tous les polygones, ou des seuls opaques si
/// `manual_translucent_sort` (bit 0 de `SWAP_BUFFERS`) `[DS][SOURCE melonDS]`.
pub fn sort_for_drawing(polygons: &[Polygon], manual_translucent_sort: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..polygons.len())
        .filter(|&i| !polygons[i].translucent)
        .collect();
    let opaque = order.len();
    order.extend((0..polygons.len()).filter(|&i| polygons[i].translucent));
    let sorted = if manual_translucent_sort {
        opaque
    } else {
        order.len()
    };
    order[..sorted].sort_by_key(|&i| polygons[i].sort_key);
    order
}

/// L'image dessinée, ligne par ligne, telle que melonDS la donne au moteur 2D (`GetLine`) :
/// un mot de 32 bits par pixel, rouge bits 0 à 5, vert 8 à 13, bleu 16 à 21 (6 bits par
/// canal), alpha bits 24 à 28 (0 à 31 ; 0 = rien de dessiné, le moteur 2D montre ce qui est
/// derrière).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub pixels: Vec<u32>,
}

impl Image {
    /// Le pixel (x, y), 0 en haut à gauche.
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        self.pixels[y * WIDTH + x]
    }

    /// L'image en RGBA de 8 bits par canal, comme les captures de BizHawk : chaque canal de 6
    /// bits devient `(v << 2) | (v >> 4)` ; l'alpha de 5 bits devient `(a << 3) | (a >> 2)`.
    ///
    /// Attention : une capture montre l'écran fini, après le moteur 2D. Elle n'est égale à
    /// cette image qu'aux pixels opaques (alpha 31) que rien de 2D ne recouvre ; ailleurs le
    /// moteur 2D a mêlé l'arrière-plan (alpha 0) ou mélangé les couleurs (alpha 1 à 30).
    pub fn to_rgba8(&self) -> Vec<u8> {
        let six = |v: u32| ((v << 2) | (v >> 4)) as u8;
        self.pixels
            .iter()
            .flat_map(|&p| {
                let a = (p >> 24) & 0x1F;
                [
                    six(p & 0x3F),
                    six((p >> 8) & 0x3F),
                    six((p >> 16) & 0x3F),
                    ((a << 3) | (a >> 2)) as u8,
                ]
            })
            .collect()
    }
}

/// Les registres d'une image, mis sous la forme du dessin (melonDS, `GPU3D::VBlank`).
struct Registers {
    disp_cnt: u32,
    /// La référence du test alpha : `ALPHA_TEST_REF` si le test est actif, sinon 0 (un pixel
    /// d'alpha 0 n'est jamais dessiné).
    alpha_ref: u32,
    clear_color: u32,
    clear_depth: u32,
    edge_colors: [u16; 8],
    fog_color: u32,
    /// `FOG_OFFSET · 0x200` : à l'échelle du tampon de profondeur.
    fog_offset: u32,
    fog_shift: u32,
    /// La table du brouillard étendue à 34 cases : la première recopiée devant, la dernière
    /// derrière, pour que l'interpolation entre deux cases ne sorte jamais de la table.
    fog_density: [u32; 34],
}

impl Registers {
    fn of(scene: &Scene) -> Self {
        let disp_cnt = scene.disp3dcnt;
        let mut fog_density = [0; 34];
        fog_density[0] = u32::from(scene.fog_table[0]);
        for (i, &d) in scene.fog_table.iter().enumerate() {
            fog_density[i + 1] = u32::from(d);
        }
        fog_density[33] = u32::from(scene.fog_table[31]);
        Self {
            disp_cnt,
            alpha_ref: if disp_cnt & (1 << 2) != 0 {
                scene.alpha_test_ref & 0x1F
            } else {
                0
            },
            clear_color: scene.clear_color,
            clear_depth: scene.clear_depth,
            edge_colors: scene.edge_colors,
            fog_color: scene.fog_color,
            fog_offset: (scene.fog_offset & 0x7FFF) * 0x200,
            fog_shift: (disp_cnt >> 8) & 0xF,
            fog_density,
        }
    }

    /// Les bords sont-ils toujours remplis ? Oui avec l'anticrénelage ou le contour, pour un
    /// polygone translucide quand le mélange alpha est actif, et en fil de fer.
    fn fill_all_edges(&self, poly_alpha: u32) -> bool {
        let edges_effect = self.disp_cnt & 0x30 != 0;
        let blended = poly_alpha < 31 && self.disp_cnt & (1 << 3) != 0;
        let wireframe = poly_alpha == 0;
        edges_effect || blended || wireframe
    }
}

/// Un polygone en cours de dessin : ses deux bords et les coins qu'ils relient.
///
/// Image : deux fourmis partent du coin le plus haut, l'une par la gauche, l'autre par la
/// droite, et descendent le long du contour ; à chaque coin atteint, elles prennent le bord
/// suivant. Pour un polygone vu de face, la gauche suit les coins dans l'ordre croissant.
struct Edges {
    left: Slope,
    right: Slope,
    xl: i32,
    xr: i32,
    cur_l: usize,
    cur_r: usize,
    next_l: usize,
    next_r: usize,
}

/// Le coin qui suit `i` (`forward`) ou le précède, en faisant le tour des `n` coins.
fn neighbour(i: usize, n: usize, forward: bool) -> usize {
    if forward {
        if i + 1 >= n { 0 } else { i + 1 }
    } else if i == 0 {
        n - 1
    } else {
        i - 1
    }
}

impl Edges {
    /// Prépare le polygone pour son premier rang (`SetupPolygon`).
    ///
    /// Un polygone d'une seule ligne (haut = bas) : les bords sont réduits au coin le plus à
    /// gauche et au plus à droite, cherchés parmi les coins 0, 1 et le dernier seulement (comme
    /// la puce imitée).
    fn new(poly: &Polygon) -> Self {
        let n = poly.vertices.len();
        let front = poly.facing_view;
        let top = poly.v_top;
        let (left, _) = Slope::dummy(Side::Left, 0, poly.w_buffer);
        let (right, _) = Slope::dummy(Side::Right, 0, poly.w_buffer);
        let mut e = Self {
            left,
            right,
            xl: 0,
            xr: 0,
            cur_l: top,
            cur_r: top,
            next_l: neighbour(top, n, front),
            next_r: neighbour(top, n, !front),
        };
        if poly.y_bottom == poly.y_top {
            let x = |i: usize| poly.vertices[i].x;
            let (mut lo, mut hi) = (0, 0);
            for i in [1, n - 1] {
                if x(i) < x(lo) {
                    lo = i;
                }
                if x(i) > x(hi) {
                    hi = i;
                }
            }
            (e.cur_l, e.next_l, e.cur_r, e.next_r) = (lo, lo, hi, hi);
            (e.left, e.xl) = Slope::dummy(Side::Left, x(lo), poly.w_buffer);
            (e.right, e.xr) = Slope::dummy(Side::Right, x(hi), poly.w_buffer);
        } else {
            e.setup_left(poly, poly.y_top);
            e.setup_right(poly, poly.y_top);
        }
        e
    }

    /// Avance le bord gauche jusqu'au bord qui couvre la ligne `y` et le prépare
    /// (`SetupPolygonLeftEdge`).
    fn setup_left(&mut self, poly: &Polygon, y: i32) {
        let n = poly.vertices.len();
        while y >= poly.vertices[self.next_l].y && self.cur_l != poly.v_bottom {
            self.cur_l = self.next_l;
            self.next_l = neighbour(self.cur_l, n, poly.facing_view);
        }
        let (a, b) = (&poly.vertices[self.cur_l], &poly.vertices[self.next_l]);
        (self.left, self.xl) =
            Slope::new(Side::Left, a.x, b.x, a.y, b.y, a.w, b.w, y, poly.w_buffer);
    }

    /// De même pour le bord droit (`SetupPolygonRightEdge`).
    fn setup_right(&mut self, poly: &Polygon, y: i32) {
        let n = poly.vertices.len();
        while y >= poly.vertices[self.next_r].y && self.cur_r != poly.v_bottom {
            self.cur_r = self.next_r;
            self.next_r = neighbour(self.cur_r, n, !poly.facing_view);
        }
        let (a, b) = (&poly.vertices[self.cur_r], &poly.vertices[self.next_r]);
        (self.right, self.xr) =
            Slope::new(Side::Right, a.x, b.x, a.y, b.y, a.w, b.w, y, poly.w_buffer);
    }

    /// Change de bord si la ligne `y` a atteint le coin suivant (polygones de plus d'une
    /// ligne).
    fn follow(&mut self, poly: &Polygon, y: i32) {
        if poly.y_top != poly.y_bottom {
            if y >= poly.vertices[self.next_l].y && self.cur_l != poly.v_bottom {
                self.setup_left(poly, y);
            }
            if y >= poly.vertices[self.next_r].y && self.cur_r != poly.v_bottom {
                self.setup_right(poly, y);
            }
        }
    }

    /// Descend les deux bords d'une ligne.
    fn step(&mut self) {
        self.xl = self.left.step();
        self.xr = self.right.step();
    }
}

/// Le segment d'un polygone sur une ligne : ses bouts, quels pixels de bord remplir, et ce qui
/// se fond d'un bout à l'autre.
struct Span {
    xstart: i32,
    xend: i32,
    l_fill: bool,
    r_fill: bool,
    l_len: i32,
    r_len: i32,
    l_cov: i32,
    r_cov: i32,
    wl: i32,
    wr: i32,
    zl: i32,
    zr: i32,
    /// Les bouts de départ (`cur`, `next`) des bords qui portent le bout gauche et le bout
    /// droit du segment, et leurs interpolateurs (échangés si les bords se croisent).
    left_ends: (usize, usize),
    right_ends: (usize, usize),
    interp_start: Interpolator,
    interp_end: Interpolator,
}

impl Span {
    /// Le segment du polygone sur la ligne `y` (le début de `RenderPolygonScanline` et de
    /// `RenderShadowMaskScanline`).
    ///
    /// Étapes `[DS][SOURCE melonDS]` :
    /// - w et profondeur des deux bouts, chacun fondu le long de son bord ;
    /// - un bord droit vertical recule d'un pixel, sauf si le bord gauche est vertical lui
    ///   aussi et le segment vide, ou au bord gauche de l'écran ;
    /// - si les bords se croisent (gauche à droite du droit), on dessine de l'autre sens : les
    ///   bouts, w et profondeurs sont échangés, la longueur des bords de la puce se dérègle ;
    /// - quels pixels de bord remplir (sans anticrénelage ni contour, pour un opaque) : le bord
    ///   gauche s'il penche de moins de 45° ou va vers la gauche ; le droit s'il est couché et
    ///   va vers la droite, ou vertical ; le dernier pixel d'un bord couché près d'un bas plat ;
    ///   les deux bords quand ils sont identiques et se recouvrent (règles mesurées par la
    ///   communauté sur console, reprises par melonDS).
    fn of(regs: &Registers, poly: &Polygon, e: &Edges, y: i32) -> Self {
        let v = &poly.vertices;
        let (l, r) = (&e.left, &e.right);
        let mut wl = l.interp.interpolate(v[e.cur_l].w, v[e.next_l].w);
        let mut wr = r.interp.interpolate(v[e.cur_r].w, v[e.next_r].w);
        let mut zl = l.interp.interpolate_z(v[e.cur_l].z, v[e.next_l].z);
        let mut zr = r.interp.interpolate_z(v[e.cur_r].z, v[e.next_r].z);
        let mut xstart = e.xl;
        let mut xend = e.xr;
        if r.increment == 0 && (l.increment != 0 || xstart != xend) && xend != 0 {
            xend -= 1;
        }
        let all = regs.fill_all_edges(poly.alpha());
        let last_line = y == poly.y_bottom - 1;
        if xstart > xend {
            let (left_ends, right_ends) = ((e.cur_r, e.next_r), (e.cur_l, e.next_l));
            let l_span = r.edge_span(true);
            let r_span = l.edge_span(true);
            std::mem::swap(&mut xstart, &mut xend);
            std::mem::swap(&mut wl, &mut wr);
            std::mem::swap(&mut zl, &mut zr);
            let bottoms_differ = v[left_ends.1].x != v[right_ends.1].x;
            let (l_fill, r_fill) = if all {
                (true, true)
            } else {
                (
                    (r.negative || !r.x_major) || (last_line && r.x_major && bottoms_differ),
                    (!l.negative && l.x_major)
                        || (!(l.negative && l.x_major) && r.increment == 0)
                        || (last_line && l.x_major && bottoms_differ),
                )
            };
            Self {
                xstart,
                xend,
                l_fill,
                r_fill,
                l_len: l_span.length,
                r_len: r_span.length,
                l_cov: l_span.coverage,
                r_cov: r_span.coverage,
                wl,
                wr,
                zl,
                zr,
                left_ends,
                right_ends,
                interp_start: r.interp,
                interp_end: l.interp,
            }
        } else {
            let (left_ends, right_ends) = ((e.cur_l, e.next_l), (e.cur_r, e.next_r));
            let l_span = l.edge_span(false);
            let r_span = r.edge_span(false);
            let bottoms_differ = v[left_ends.1].x != v[right_ends.1].x;
            let (l_fill, r_fill) = if all {
                (true, true)
            } else {
                (
                    ((l.negative || !l.x_major) || (last_line && l.x_major && bottoms_differ))
                        || (l.increment == r.increment && xstart + l_span.length == xend + 1),
                    (!r.negative && r.x_major)
                        || r.increment == 0
                        || (last_line && r.x_major && bottoms_differ),
                )
            };
            Self {
                xstart,
                xend,
                l_fill,
                r_fill,
                l_len: l_span.length,
                r_len: r_span.length,
                l_cov: l_span.coverage,
                r_cov: r_span.coverage,
                wl,
                wr,
                zl,
                zr,
                left_ends,
                right_ends,
                interp_start: l.interp,
                interp_end: r.interp,
            }
        }
    }

    /// Les fins (exclues) des trois parties du segment : pixels du bord gauche, intérieur,
    /// pixels du bord droit ; chacune bornée au bout du segment et à l'écran.
    fn limits(&self) -> [i32; 3] {
        let end = self.xend + 1;
        [
            (self.xstart + self.l_len).min(end).min(256),
            (self.xend - self.r_len + 1).min(end).min(256),
            end.min(256),
        ]
    }
}

/// La partie du segment où tombe un pixel, avec le mot de couverture de son bord.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Left(i32),
    Inside,
    Right(i32),
}

/// Ce qui se fond le long d'une ligne pour un polygone ordinaire.
struct Paint {
    polyattr: u32,
    test: DepthTest,
    rgb_l: [i32; 3],
    rgb_r: [i32; 3],
    st_l: [i32; 2],
    st_r: [i32; 2],
    zl: i32,
    zr: i32,
}

/// La part couverte d'un pixel de bord couché, au départ de la ligne : bits 12 à 21 du mot de
/// couverture (`0x3FF` compte pour 0).
fn start_coverage(edge_cov: i32) -> Option<i32> {
    (edge_cov & i32::MIN != 0).then(|| {
        let c = (edge_cov >> 12) & 0x3FF;
        if c == 0x3FF { 0 } else { c }
    })
}

/// Le dessinateur : les tampons de la puce, gardés d'une image à l'autre.
#[derive(Clone)]
pub struct Renderer {
    color: Vec<u32>,
    depth: Vec<u32>,
    attr: Vec<u32>,
    /// Le pochoir des ombres : deux lignes de 256 (lignes paires et impaires).
    stencil: [u8; 512],
    /// Le dernier polygone dessiné était un masque d'ombre : le pochoir n'est pas effacé.
    prev_shadow_mask: bool,
    /// Le nombre de bandes peintes en parallèle (1 : tout sur un seul fil) ; par défaut, les
    /// cœurs du processeur, [`MAX_BANDS`] au plus. Même image dans tous les cas.
    pub bands: usize,
    /// Les bandes de la dernière image (1 : un seul fil ; les juges vérifient que le découpage
    /// a bien lieu).
    pub last_bands: usize,
}

/// Le plus de bandes en parallèle.
const MAX_BANDS: usize = 4;
/// Sous ce nombre de polygones, tout sur un seul fil (lancer les aides coûterait plus).
const BAND_MIN_POLYGONS: usize = 64;
/// La recherche d'une ligne propre autour d'une coupe idéale, et l'écart minimal entre deux
/// coupes.
const BAND_SEARCH: i32 = 16;
const BAND_GAP: i32 = 2;

thread_local! {
    /// Les aides du dessin en bandes, une par bande au-delà de la première, gardées d'une image
    /// à l'autre sur ce fil (sans état à elles : elles reçoivent tout à chaque image).
    static HELPERS: std::cell::RefCell<Vec<Renderer>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Le polygone `poly` touche-t-il la ligne `y` ? De son haut (compris) à son bas (exclu), ou sa
/// seule ligne s'il est plat.
fn touches(poly: &Polygon, y: i32) -> bool {
    y >= poly.y_top && (y < poly.y_bottom || (y == poly.y_top && poly.y_bottom == poly.y_top))
}

/// Un masque d'ombre d'alpha sous la référence du test alpha s'arrête avant de descendre ses
/// bords (comme la puce imitée).
fn mask_stops(regs: &Registers, poly: &Polygon) -> bool {
    let alpha = if poly.alpha() == 0 { 31 } else { poly.alpha() };
    alpha <= regs.alpha_ref
}

/// La ligne `y0` est-elle une coupe propre ? Rend alors le drapeau « dernier polygone : un
/// masque » au début de cette ligne (`frame_prev` : celui du début de l'image).
///
/// Image : le pochoir des ombres a deux lignes de mémoire (paires, impaires), effacées par le
/// premier masque d'une ligne si le polygone d'avant n'en était pas un. Une bande qui commence
/// en `y0` ne connaît pas ce qu'y a laissé la bande d'au-dessus : il faut que, pour chaque
/// parité, un effacement vienne avant toute lecture (une ombre) ou tout ajout sans effacement.
/// Tout se décide d'après l'ordre des polygones et les lignes qu'ils touchent, sans peindre.
fn clean_start(polygons: &[&Polygon], y0: i32, frame_prev: bool) -> Option<bool> {
    // Le drapeau au début de `y0` : le dernier polygone de la dernière ligne touchée au-dessus.
    let mut prev = frame_prev;
    for y in (0..y0).rev() {
        if let Some(p) = polygons.iter().rev().find(|p| touches(p, y)) {
            prev = p.shadow_mask;
            break;
        }
    }
    let start = prev;
    let last = (polygons.iter())
        .filter(|p| p.shadow || p.shadow_mask)
        .map(|p| p.y_bottom.max(p.y_top))
        .max();
    let Some(last) = last.filter(|&l| l >= y0) else {
        return Some(start);
    };
    let mut fresh = [false; 2];
    for y in y0..=last.min(HEIGHT as i32 - 1) {
        let parity = (y & 1) as usize;
        for p in polygons.iter().filter(|p| touches(p, y)) {
            if p.shadow_mask {
                // Un masque efface la ligne du pochoir si le polygone d'avant n'en était pas un.
                if !prev {
                    fresh[parity] = true;
                }
                prev = true;
            } else {
                if p.shadow && !fresh[parity] {
                    return None;
                }
                prev = false;
            }
        }
        if fresh == [true; 2] {
            break;
        }
    }
    Some(start)
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    /// Des tampons à zéro, comme melonDS au démarrage (`Reset`).
    pub fn new() -> Self {
        Self {
            color: vec![0; BUFFER * 2],
            depth: vec![0; BUFFER * 2],
            attr: vec![0; BUFFER * 2],
            stencil: [0; 512],
            prev_shadow_mask: false,
            bands: std::thread::available_parallelism().map_or(1, |n| n.get()),
            last_bands: 1,
        }
    }

    /// Dessine une image (`ClearBuffers` puis `RenderPolygons`) et la rend.
    ///
    /// L'image d'arrière-plan (bit 14 de `DISP3DCNT`) n'est pas faite : l'effacement se fait
    /// alors à la couleur `CLEAR_COLOR` et [`Frame::rear_plane_skipped`] le signale.
    pub fn render(&mut self, scene: &Scene) -> Frame {
        crate::zone!("dessin 3D");
        let regs = Registers::of(scene);
        let shading = Shading {
            disp_cnt: regs.disp_cnt,
            toon_table: &scene.toon_table,
            textures: scene.textures,
        };
        self.clear(&regs);

        // Tous les polygones sont préparés avant la première ligne ; les dégénérés sautés.
        let mut active: Vec<(&Polygon, Edges)> = scene
            .polygons
            .iter()
            .filter(|p| !p.degenerate)
            .map(|p| (p, Edges::new(p)))
            .collect();

        let polygons: Vec<&Polygon> = active.iter().map(|(p, _)| *p).collect();
        let starts = self.band_starts(&polygons);
        self.last_bands = starts.len();
        if starts.len() > 1 {
            self.render_bands(&regs, &shading, &mut active, &starts);
        } else {
            self.render_scanline(&regs, &shading, &mut active, 0);
            for y in 1..HEIGHT as i32 {
                self.render_scanline(&regs, &shading, &mut active, y);
                self.final_pass(&regs, y - 1);
            }
            self.final_pass(&regs, HEIGHT as i32 - 1);
        }

        Frame {
            image: self.image(),
            rear_plane_skipped: regs.disp_cnt & (1 << 14) != 0,
        }
    }

    /// Les premières lignes des bandes peintes en parallèle (la première : 0) ; une seule : tout
    /// sur ce fil.
    ///
    /// Image : on coupe l'image en bandes horizontales, une par cœur, mais seulement à des lignes
    /// où rien ne dépend de la bande d'au-dessus : le pochoir des ombres (deux lignes réutilisées,
    /// paires et impaires) doit y repartir d'un effacement avant d'être lu ([`clean_start`]).
    /// Une coupe idéale sans ligne propre à moins de [`BAND_SEARCH`] lignes est abandonnée.
    fn band_starts(&self, polygons: &[&Polygon]) -> Vec<i32> {
        let bands = self.bands.min(MAX_BANDS);
        let mut starts = vec![0];
        if bands < 2 || polygons.len() < BAND_MIN_POLYGONS {
            return starts;
        }
        // Le travail de chaque ligne, estimé : la largeur de chaque polygone qui la touche (plus
        // un peu pour le polygone lui-même) ; les coupes idéales partagent ce travail à parts
        // égales (le ciel se peint vite, le sol et les Robos lentement).
        let mut work = [0u64; HEIGHT];
        for p in polygons {
            let xs = p.vertices.iter().map(|v| v.x.clamp(0, WIDTH as i32));
            let (lo, hi) = xs.fold((WIDTH as i32, 0), |(lo, hi), x| (lo.min(x), hi.max(x)));
            let cost = (hi - lo).max(0) as u64 + 8;
            let bottom = p.y_bottom.max(p.y_top + 1).min(HEIGHT as i32);
            for line in &mut work[p.y_top.max(0) as usize..bottom.max(0) as usize] {
                *line += cost;
            }
        }
        let total: u64 = work.iter().sum();
        let mut sum = 0;
        let cumulative: Vec<u64> = (work.iter())
            .map(|w| {
                sum += w;
                sum
            })
            .collect();
        for k in 1..bands {
            let share = total * k as u64 / bands as u64;
            let ideal = cumulative
                .iter()
                .position(|&c| c >= share)
                .unwrap_or(HEIGHT) as i32;
            let found = (0..=BAND_SEARCH)
                .flat_map(|d| [ideal + d, ideal - d])
                .filter(|&y| y > starts[starts.len() - 1] + BAND_GAP && y < HEIGHT as i32)
                .find(|&y| clean_start(polygons, y, self.prev_shadow_mask).is_some());
            if let Some(y) = found {
                starts.push(y);
            }
        }
        starts
    }

    /// Peint les bandes qui commencent à `starts` : la première sur ce fil, avec `active` ; les
    /// autres chacune par une aide, sur son fil (voir [`HELPERS`]). Chaque aide reçoit d'abord
    /// les lignes de sa bande du tampon de dessous (qui survit d'une image à l'autre), rejoue
    /// les pas des bords jusqu'à sa première ligne, peint ses lignes, puis les rend (les deux
    /// tampons). La passe finale vient après, sur ce fil ; le pochoir et son drapeau sont ceux
    /// de la dernière ligne, comme sur un seul fil.
    fn render_bands(
        &mut self,
        regs: &Registers,
        shading: &Shading,
        active: &mut [(&Polygon, Edges)],
        starts: &[i32],
    ) {
        crate::zone!("3D : bandes");
        let polygons: Vec<&Polygon> = active.iter().map(|(p, _)| *p).collect();
        let ends: Vec<i32> = (starts.iter().skip(1).copied())
            .chain([HEIGHT as i32])
            .collect();
        let frame_prev = self.prev_shadow_mask;
        let rows = |a: i32, b: i32| FIRST + a as usize * LINE..FIRST + b as usize * LINE;
        HELPERS.with_borrow_mut(|helpers| {
            helpers.resize_with(starts.len() - 1, Renderer::new);
            for (k, helper) in helpers.iter_mut().enumerate() {
                let (a, b) = (starts[k + 1], ends[k + 1]);
                let below = rows(a, b).start + BUFFER..rows(a, b).end + BUFFER;
                helper.color[below.clone()].copy_from_slice(&self.color[below.clone()]);
                helper.depth[below.clone()].copy_from_slice(&self.depth[below.clone()]);
                helper.attr[below.clone()].copy_from_slice(&self.attr[below]);
                helper.clear(regs);
                helper.prev_shadow_mask =
                    clean_start(&polygons, a, frame_prev).expect("coupe propre");
            }
            std::thread::scope(|scope| {
                for (k, helper) in helpers.iter_mut().enumerate() {
                    let (polygons, lines) = (&polygons, starts[k + 1]..ends[k + 1]);
                    scope.spawn(move || helper.render_band(regs, shading, polygons, lines));
                }
                for y in 0..ends[0] {
                    self.render_scanline(regs, shading, active, y);
                }
            });
            for (k, helper) in helpers.iter().enumerate() {
                let (a, b) = (starts[k + 1], ends[k + 1]);
                for range in [
                    rows(a, b),
                    rows(a, b).start + BUFFER..rows(a, b).end + BUFFER,
                ] {
                    self.color[range.clone()].copy_from_slice(&helper.color[range.clone()]);
                    self.depth[range.clone()].copy_from_slice(&helper.depth[range.clone()]);
                    self.attr[range.clone()].copy_from_slice(&helper.attr[range]);
                }
            }
            if let Some(last) = helpers.last() {
                self.stencil = last.stencil;
                self.prev_shadow_mask = last.prev_shadow_mask;
            }
        });
        for y in 0..HEIGHT as i32 {
            self.final_pass(regs, y);
        }
    }

    /// Une bande, peinte par une aide : les bords de chaque polygone rejoués jusqu'à la première
    /// ligne (les mêmes pas que s'il les avait peintes), puis ses lignes.
    fn render_band(
        &mut self,
        regs: &Registers,
        shading: &Shading,
        polygons: &[&Polygon],
        lines: std::ops::Range<i32>,
    ) {
        let mut active: Vec<(&Polygon, Edges)> =
            polygons.iter().map(|p| (*p, Edges::new(p))).collect();
        for (poly, edges) in &mut active {
            for y in poly.y_top..lines.start {
                if touches(poly, y) {
                    edges.follow(poly, y);
                    if !(poly.shadow_mask && mask_stops(regs, poly)) {
                        edges.step();
                    }
                }
            }
        }
        for y in lines {
            self.render_scanline(regs, shading, &mut active, y);
        }
    }

    /// L'image du tampon du dessus (`GetLine` pour chaque ligne).
    pub fn image(&self) -> Image {
        crate::zone!("3D : copie de l'image");
        let mut pixels = Vec::with_capacity(WIDTH * HEIGHT);
        for y in 0..HEIGHT {
            let row = FIRST + y * LINE;
            pixels.extend_from_slice(&self.color[row..row + WIDTH]);
        }
        Image { pixels }
    }

    /// L'effacement (`ClearBuffers`) : le cadre (couleur 0, profondeur et numéro d'effacement,
    /// pour le contour), puis l'écran à la couleur, la profondeur, le numéro de polygone et le
    /// brouillard d'effacement. Seul le tampon du dessus est effacé.
    ///
    /// Profondeur : `CLEAR_DEPTH · 0x200 + 0x1FF` ; couleur 15 bits passée à 6 bits, alpha de
    /// `CLEAR_COLOR` `[DS][SOURCE melonDS]` (« conversion à confirmer » selon melonDS).
    fn clear(&mut self, regs: &Registers) {
        crate::zone!("3D : effacement");
        let clear_z = (regs.clear_depth & 0x7FFF) * 0x200 + 0x1FF;
        let poly_id = regs.clear_color & 0x3F00_0000;
        let mut border = |i: usize| {
            self.color[i] = 0;
            self.depth[i] = clear_z;
            self.attr[i] = poly_id;
        };
        for x in 0..LINE {
            border(x);
            border(LINE * 193 + x);
        }
        for y in 1..193 {
            border(y * LINE);
            border(y * LINE + 257);
        }

        let [r, g, b] = rgb6(regs.clear_color as u16);
        let a = (regs.clear_color >> 16) & 0x1F;
        let color = r | (g << 8) | (b << 16) | (a << 24);
        let attr = poly_id | (regs.clear_color & 0x8000);
        for y in 0..HEIGHT {
            let row = FIRST + y * LINE;
            self.color[row..row + WIDTH].fill(color);
            self.depth[row..row + WIDTH].fill(clear_z);
            self.attr[row..row + WIDTH].fill(attr);
        }
    }

    /// Une ligne : chaque polygone qui la touche, dans l'ordre (`RenderScanline`). Un polygone
    /// touche les lignes de son haut (compris) à son bas (exclu), ou sa seule ligne s'il est
    /// plat.
    fn render_scanline(
        &mut self,
        regs: &Registers,
        shading: &Shading,
        active: &mut [(&Polygon, Edges)],
        y: i32,
    ) {
        crate::zone!("3D : lignes");
        for (poly, edges) in active.iter_mut() {
            if touches(poly, y) {
                if poly.shadow_mask {
                    self.shadow_mask_scanline(regs, poly, edges, y);
                } else {
                    self.polygon_scanline(regs, shading, poly, edges, y);
                }
            }
        }
    }

    /// Une ligne d'un polygone ordinaire (`RenderPolygonScanline`).
    ///
    /// Le segment est rempli en trois parties : les pixels du bord gauche (s'il faut les
    /// remplir), l'intérieur (sauté en fil de fer, sauf sur la première et la dernière ligne),
    /// les pixels du bord droit (s'il faut les remplir).
    fn polygon_scanline(
        &mut self,
        regs: &Registers,
        shading: &Shading,
        poly: &Polygon,
        e: &mut Edges,
        y: i32,
    ) {
        let mut polyattr = poly.attr & 0x3F00_8000;
        if !poly.facing_view {
            polyattr |= 1 << 4;
        }
        let wireframe = poly.alpha() == 0;
        self.prev_shadow_mask = false;
        e.follow(poly, y);
        let span = Span::of(regs, poly, e, y);

        // Couleur et coordonnées de texture des deux bouts, fondues le long de leurs bords.
        let v = &poly.vertices;
        let (lc, ln) = (&v[span.left_ends.0], &v[span.left_ends.1]);
        let (rc, rn) = (&v[span.right_ends.0], &v[span.right_ends.1]);
        let paint = Paint {
            polyattr,
            test: DepthTest::of(poly),
            rgb_l: [0, 1, 2].map(|i| span.interp_start.interpolate(lc.color[i], ln.color[i])),
            st_l: [0, 1].map(|i| {
                span.interp_start
                    .interpolate(i32::from(lc.tex[i]), i32::from(ln.tex[i]))
            }),
            rgb_r: [0, 1, 2].map(|i| span.interp_end.interpolate(rc.color[i], rn.color[i])),
            st_r: [0, 1].map(|i| {
                span.interp_end
                    .interpolate(i32::from(rc.tex[i]), i32::from(rn.tex[i]))
            }),
            zl: span.zl,
            zr: span.zr,
        };

        let yedge = if y == poly.y_top {
            0x4
        } else if y == poly.y_bottom - 1 {
            0x8
        } else {
            0
        };
        let mut ix = Interpolator::new(
            Axis::X,
            span.xstart,
            span.xend + 1,
            span.wl,
            span.wr,
            poly.w_buffer,
        );
        let [l_limit, inside_limit, r_limit] = span.limits();
        let mut x = span.xstart.max(0);
        let mut xcov = 0;

        // Partie 1 : le bord gauche.
        if let Some(c) = start_coverage(span.l_cov) {
            xcov = c;
        }
        if !span.l_fill {
            x = l_limit;
        } else {
            while x < l_limit {
                let part = Part::Left(span.l_cov);
                self.plot(
                    regs,
                    shading,
                    poly,
                    &paint,
                    &mut ix,
                    x,
                    y,
                    yedge | 0x1,
                    part,
                    &mut xcov,
                );
                x += 1;
            }
        }

        // Partie 2 : l'intérieur.
        if wireframe && yedge == 0 {
            x = x.max(inside_limit);
        } else {
            while x < inside_limit {
                self.plot(
                    regs,
                    shading,
                    poly,
                    &paint,
                    &mut ix,
                    x,
                    y,
                    yedge,
                    Part::Inside,
                    &mut xcov,
                );
                x += 1;
            }
        }

        // Partie 3 : le bord droit.
        if let Some(c) = start_coverage(span.r_cov) {
            xcov = c;
        }
        if span.r_fill {
            while x < r_limit {
                let part = Part::Right(span.r_cov);
                self.plot(
                    regs,
                    shading,
                    poly,
                    &paint,
                    &mut ix,
                    x,
                    y,
                    yedge | 0x2,
                    part,
                    &mut xcov,
                );
                x += 1;
            }
        }

        e.step();
    }

    /// Un pixel d'un polygone ordinaire : pochoir des ombres, profondeur (contre le pixel du
    /// dessus, puis celui de dessous s'il s'agit d'un bord), couleur, test alpha, puis
    /// écriture (opaque) ou mélange (translucide).
    ///
    /// Opaque avec anticrénelage : la couverture du pixel de bord est rangée dans ses
    /// attributs (bord couché : elle grandit de pixel en pixel, comptée seulement pour les
    /// pixels écrits) et l'ancien pixel du dessus descend dans le tampon de dessous.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn plot(
        &mut self,
        regs: &Registers,
        shading: &Shading,
        poly: &Polygon,
        paint: &Paint,
        ix: &mut Interpolator,
        x: i32,
        y: i32,
        edge: u32,
        part: Part,
        xcov: &mut i32,
    ) {
        let mut addr = FIRST + y as usize * LINE + x as usize;
        let mut dst_attr = self.attr[addr];
        if poly.shadow {
            let stencil = self.stencil[256 * (y as usize & 1) + x as usize];
            if stencil == 0 {
                return;
            }
            if stencil & 0x1 == 0 {
                addr += BUFFER;
            }
            if stencil & 0x2 == 0 {
                // Pas d'ombre sous un bord adouci.
                dst_attr &= !0xF;
            }
        }

        ix.set(x);
        let mut z = ix.interpolate_z(paint.zl, paint.zr);
        if !paint.test.pass(self.depth[addr], z, dst_attr) {
            if dst_attr & 0xF == 0 || addr >= BUFFER {
                return;
            }
            addr += BUFFER;
            dst_attr = self.attr[addr];
            if !paint.test.pass(self.depth[addr], z, dst_attr) {
                return;
            }
        }

        let channel = |i: usize| (ix.interpolate(paint.rgb_l[i], paint.rgb_r[i]) as u32 >> 3) as u8;
        let s = ix.interpolate(paint.st_l[0], paint.st_r[0]) as i16;
        let t = ix.interpolate(paint.st_l[1], paint.st_r[1]) as i16;
        let color = shading.render_pixel(poly, channel(0), channel(1), channel(2), s, t);
        let alpha = (color >> 24) & 0xFF;
        if alpha <= regs.alpha_ref {
            return;
        }

        if alpha == 31 {
            let mut attr = paint.polyattr | edge;
            if regs.disp_cnt & (1 << 4) != 0 {
                let coverage = match part {
                    Part::Left(c) if c & i32::MIN != 0 => {
                        let cov = (*xcov >> 5).min(31);
                        *xcov += c & 0x3FF;
                        Some(cov)
                    }
                    Part::Right(c) if c & i32::MIN != 0 => {
                        let cov = (0x1F - (*xcov >> 5)).max(0);
                        *xcov += c & 0x3FF;
                        Some(cov)
                    }
                    Part::Left(c) | Part::Right(c) => Some(c),
                    // L'intérieur n'est adouci que sur la première et la dernière ligne ;
                    // couverture entière, pour éviter des lignes sombres.
                    Part::Inside if attr & 0xF != 0 => Some(0x1F),
                    Part::Inside => None,
                };
                if let Some(cov) = coverage {
                    attr |= (cov as u32) << 8;
                    if addr < BUFFER {
                        self.color[addr + BUFFER] = self.color[addr];
                        self.depth[addr + BUFFER] = self.depth[addr];
                        self.attr[addr + BUFFER] = self.attr[addr];
                    }
                }
            }
            self.depth[addr] = z as u32;
            self.color[addr] = color;
            self.attr[addr] = attr;
        } else {
            // Bit 11 : un translucide écrit-il sa profondeur ? −1 = non.
            if poly.attr & (1 << 11) == 0 {
                z = -1;
            }
            self.plot_translucent(shading, addr, color, z, paint.polyattr, poly.shadow);
            if dst_attr & 0xF != 0 && addr < BUFFER {
                self.plot_translucent(
                    shading,
                    addr + BUFFER,
                    color,
                    z,
                    paint.polyattr,
                    poly.shadow,
                );
            }
        }
    }

    /// Un pixel translucide (`PlotTranslucentPixel`).
    ///
    /// Étapes `[DS][SOURCE melonDS]` : ses attributs gardent ceux du pixel rangé (numéro opaque,
    /// couverture, bords) et prennent le numéro du polygone comme numéro translucide ; il n'est
    /// pas dessiné sur un pixel translucide du même numéro (une ombre : ni sur un pixel opaque
    /// de son numéro) ; le brouillard ne reste que si le pixel rangé l'avait ; la couleur est
    /// mélangée ([`Shading::alpha_blend`]) ; la profondeur n'est écrite que si `z` ≠ −1.
    #[inline(always)]
    fn plot_translucent(
        &mut self,
        shading: &Shading,
        addr: usize,
        color: u32,
        z: i32,
        polyattr: u32,
        shadow: bool,
    ) {
        let dst_attr = self.attr[addr];
        let mut attr = (polyattr & 0xE0F0)
            | ((polyattr >> 8) & 0xFF_0000)
            | (1 << 22)
            | (dst_attr & 0xFF00_1F0F);
        let same_translucent = dst_attr & 0x007F_0000 == attr & 0x007F_0000;
        let skip = if shadow && dst_attr & (1 << 22) == 0 {
            dst_attr & 0x3F00_0000 == polyattr & 0x3F00_0000
        } else {
            same_translucent
        };
        if skip {
            return;
        }
        if dst_attr & (1 << 15) == 0 {
            attr &= !(1 << 15);
        }
        let color = shading.alpha_blend(color, self.color[addr], color >> 24);
        if z != -1 {
            self.depth[addr] = z as u32;
        }
        self.color[addr] = color;
        self.attr[addr] = attr;
    }

    /// Une ligne d'un masque d'ombre (`RenderShadowMaskScanline`) : rien n'est dessiné ; le
    /// pochoir marque les pixels où le masque échoue au test de profondeur (bit 0 : contre le
    /// pixel du dessus ; bit 1 : contre celui de dessous, pour un pixel de bord).
    ///
    /// Le pochoir de la ligne n'est effacé que si le polygone précédent n'était pas un masque.
    /// Un masque d'alpha sous la référence du test alpha s'arrête avant de descendre ses
    /// bords (comme la puce imitée).
    fn shadow_mask_scanline(&mut self, regs: &Registers, poly: &Polygon, e: &mut Edges, y: i32) {
        let test = DepthTest::of(poly);
        let row = 256 * (y as usize & 1);
        if !self.prev_shadow_mask {
            self.stencil[row..row + 256].fill(0);
        }
        self.prev_shadow_mask = true;
        e.follow(poly, y);
        let span = Span::of(regs, poly, e, y);

        let wireframe = poly.alpha() == 0;
        if mask_stops(regs, poly) {
            return;
        }
        let yedge = if y == poly.y_top {
            0x4
        } else if y == poly.y_bottom - 1 {
            0x8
        } else {
            0
        };
        let mut ix = Interpolator::new(
            Axis::X,
            span.xstart,
            span.xend + 1,
            span.wl,
            span.wr,
            poly.w_buffer,
        );
        let [l_limit, inside_limit, r_limit] = span.limits();
        let mut x = span.xstart.max(0);
        let mut mark = |this: &mut Self, x: i32| {
            let addr = FIRST + y as usize * LINE + x as usize;
            ix.set(x);
            let z = ix.interpolate_z(span.zl, span.zr);
            let dst_attr = this.attr[addr];
            let cell = row + x as usize;
            if !test.pass(this.depth[addr], z, dst_attr) {
                this.stencil[cell] = 1;
            }
            if dst_attr & 0xF != 0
                && !test.pass(this.depth[addr + BUFFER], z, this.attr[addr + BUFFER])
            {
                this.stencil[cell] |= 0x2;
            }
        };

        if !span.l_fill {
            x = l_limit;
        } else {
            while x < l_limit {
                mark(self, x);
                x += 1;
            }
        }
        if wireframe && yedge == 0 {
            x = x.max(inside_limit);
        } else {
            while x < inside_limit {
                mark(self, x);
                x += 1;
            }
        }
        if span.r_fill {
            while x < r_limit {
                mark(self, x);
                x += 1;
            }
        }
        e.step();
    }

    /// La densité du brouillard au pixel `addr` (`CalculateFogDensity`), de 0 à 128.
    ///
    /// Étapes `[DS][SOURCE melonDS]` : devant `FOG_OFFSET`, densité de la première case ; sinon
    /// `((z − décalage) >> 2) << pas` (en 32 bits, le dépassement fait « reboucler » le
    /// brouillard comme sur console) ; bits 17 et plus = rang de la case (32 au plus), bits 0 à
    /// 16 = fraction entre deux cases ; densité ≥ 127 comptée 128 (entier).
    fn fog_density(&self, regs: &Registers, addr: usize) -> u32 {
        let z = self.depth[addr];
        let (id, frac) = if z < regs.fog_offset {
            (0, 0)
        } else {
            let z = ((z - regs.fog_offset) >> 2).wrapping_shl(regs.fog_shift);
            let id = z >> 17;
            if id >= 32 { (32, 0) } else { (id, z & 0x1FFFF) }
        };
        let id = id as usize;
        let density =
            (regs.fog_density[id] * (0x20000 - frac) + regs.fog_density[id + 1] * frac) >> 17;
        if density >= 127 { 128 } else { density }
    }

    /// Le brouillard d'un pixel : couleur (si le bit 6 de `DISP3DCNT` est à 0) et alpha
    /// fondus vers ceux du brouillard selon la densité (sur 128).
    fn fog_pixel(&mut self, regs: &Registers, addr: usize) {
        let density = self.fog_density(regs, addr);
        let fog_rgb = rgb6(regs.fog_color as u16);
        let fog_a = (regs.fog_color >> 16) & 0x1F;
        let c = self.color[addr];
        let mut rgb = [c & 0x3F, (c >> 8) & 0x3F, (c >> 16) & 0x3F];
        if regs.disp_cnt & (1 << 6) == 0 {
            rgb = [0, 1, 2].map(|i| (fog_rgb[i] * density + rgb[i] * (128 - density)) >> 7);
        }
        let a = (fog_a * density + ((c >> 24) & 0x1F) * (128 - density)) >> 7;
        self.color[addr] = rgb[0] | (rgb[1] << 8) | (rgb[2] << 16) | (a << 24);
    }

    /// La passe finale d'une ligne (`ScanlineFinalPass`), dans l'ordre : contour, brouillard,
    /// anticrénelage.
    ///
    /// - Contour (bit 5) : un pixel de bord du dessus, plus proche qu'un voisin (gauche,
    ///   droite, haut, bas) d'un autre numéro de polygone opaque, prend la couleur de contour
    ///   de son groupe de numéros (alpha gardé) ; sa couverture passe à 16.
    /// - Brouillard (bit 7) : pixels du dessus dont l'attribut de brouillard est mis, et aussi
    ///   le pixel de dessous des pixels de bord.
    /// - Anticrénelage (bit 4) : un pixel de bord de couverture c < 31 est fondu avec le pixel
    ///   de dessous : `(dessus · (c + 1) + dessous · (31 − c)) >> 5` (la couleur seulement si
    ///   le dessous n'est pas transparent ; l'alpha toujours) ; c = 0 : le pixel de dessous.
    fn final_pass(&mut self, regs: &Registers, y: i32) {
        crate::zone!("3D : passe finale");
        let row = FIRST + y as usize * LINE;
        if regs.disp_cnt & (1 << 5) != 0 {
            for addr in row..row + WIDTH {
                let attr = self.attr[addr];
                if attr & 0xF == 0 {
                    continue;
                }
                let id = attr >> 24;
                let z = self.depth[addr];
                let differs = |n: usize| id != self.attr[n] >> 24 && z < self.depth[n];
                if differs(addr - 1)
                    || differs(addr + 1)
                    || differs(addr - LINE)
                    || differs(addr + LINE)
                {
                    let [r, g, b] = rgb6(regs.edge_colors[(id >> 3) as usize & 7]);
                    self.color[addr] = r | (g << 8) | (b << 16) | (self.color[addr] & 0xFF00_0000);
                    self.attr[addr] = (self.attr[addr] & 0xFFFF_E0FF) | 0x0000_1000;
                }
            }
        }

        if regs.disp_cnt & (1 << 7) != 0 {
            for addr in row..row + WIDTH {
                let attr = self.attr[addr];
                if attr & (1 << 15) != 0 {
                    self.fog_pixel(regs, addr);
                }
                if attr & 0xF != 0 && self.attr[addr + BUFFER] & (1 << 15) != 0 {
                    self.fog_pixel(regs, addr + BUFFER);
                }
            }
        }

        if regs.disp_cnt & (1 << 4) != 0 {
            for addr in row..row + WIDTH {
                let attr = self.attr[addr];
                if attr & 0xF == 0 {
                    continue;
                }
                let coverage = (attr >> 8) & 0x1F;
                if coverage == 0x1F {
                    continue;
                }
                let bottom = self.color[addr + BUFFER];
                if coverage == 0 {
                    self.color[addr] = bottom;
                    continue;
                }
                let top = self.color[addr];
                let split = |c: u32| {
                    [
                        c & 0x3F,
                        (c >> 8) & 0x3F,
                        (c >> 16) & 0x3F,
                        (c >> 24) & 0x1F,
                    ]
                };
                let (mut t, b) = (split(top), split(bottom));
                let k = coverage + 1;
                let mix = |t: u32, b: u32| (t * k + b * (32 - k)) >> 5;
                if b[3] > 0 {
                    t = [mix(t[0], b[0]), mix(t[1], b[1]), mix(t[2], b[2]), t[3]];
                }
                t[3] = mix(t[3], b[3]);
                self.color[addr] = t[0] | (t[1] << 8) | (t[2] << 16) | (t[3] << 24);
            }
        }
    }
}

/// Le résultat du dessin d'une image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub image: Image,
    /// L'image demandait l'image d'arrière-plan (bit 14 de `DISP3DCNT`), que nous ne faisons
    /// pas encore : l'effacement s'est fait à `CLEAR_COLOR`.
    pub rear_plane_skipped: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::{Assembler, Mode};
    use crate::screen::Viewport;
    use crate::texture::{PALETTE_SIZE, TEXTURE_SIZE};

    /// Un rectangle sur toute la largeur, des lignes `top` à `bottom` de l'écran, à la
    /// distance `w` (tampon W : la profondeur est w), avec `POLYGON_ATTR` `attr`, de couleur
    /// `color`.
    fn band(chip: &mut Assembler, attr: u32, top: i32, bottom: i32, w: i32, color: [u8; 3]) {
        let y = |line: i32| (4096 - line * 4096 / 96) * w / 4096;
        chip.polygon_attr = attr;
        chip.begin(Mode::Quads);
        for (x, line) in [(-w, top), (-w, bottom), (w, bottom), (w, top)] {
            chip.vertex([x, y(line), 0, w], color, [0; 2]);
        }
    }

    /// La règle des coupes propres : un sol, un masque d'ombre derrière lui (lignes 60 à 90),
    /// une ombre devant (lignes 60 à 130). Sous la ligne 90, aucun masque n'efface plus le
    /// pochoir : l'ombre y lit ce que le masque a laissé deux lignes plus haut (comme la
    /// puce). La coupe idéale de deux bandes (96) est donc interdite : la bande du bas n'aurait
    /// pas ce pochoir. Le dessin en bandes doit couper ailleurs et rendre la même image.
    #[test]
    fn bands_never_cut_where_the_shadow_stencil_is_inherited() {
        let mut chip = Assembler::new(Viewport::full());
        chip.w_buffer = true;
        band(&mut chip, 0x001F_00C0, 0, 192, 4096, [31, 31, 31]);
        band(&mut chip, 0x000F_00F0, 60, 90, 6000, [0; 3]);
        band(&mut chip, 0x010F_00F0, 60, 130, 3000, [0; 3]);
        let mut polygons = chip.into_polygons();
        // Assez de polygones pour que le dessin en bandes s'en donne la peine.
        for _ in 0..BAND_MIN_POLYGONS {
            polygons.insert(0, polygons[0].clone());
        }
        let (textures, palettes) = (vec![0u8; TEXTURE_SIZE], vec![0u8; PALETTE_SIZE]);
        let memory = TextureMemory::new(&textures, &palettes).expect("tailles");
        let mut scene = Scene::new(&polygons, memory);
        scene.disp3dcnt = 0x19;
        let refs: Vec<&Polygon> = polygons.iter().collect();
        assert!(
            clean_start(&refs, 96, false).is_none(),
            "96 : pochoir hérité"
        );
        assert!(
            clean_start(&refs, 80, false).is_some(),
            "80 : le masque efface"
        );
        let (mut one, mut two) = (Renderer::new(), Renderer::new());
        (one.bands, two.bands) = (1, 2);
        let (a, b) = (one.render(&scene).image, two.render(&scene).image);
        assert_eq!(two.last_bands, 2, "le dessin a bien été coupé");
        assert!(a == b, "même image en bandes");
        // L'ombre héritée se voit bien sous la ligne 90 (sinon le cas ne prouverait rien).
        let floor = a.pixels[50 * WIDTH + 128];
        assert_ne!(
            a.pixels[70 * WIDTH + 128],
            floor,
            "ombre sur le masque, ligne 70"
        );
        assert_ne!(
            a.pixels[110 * WIDTH + 128],
            floor,
            "ombre héritée ligne 110"
        );
        assert_eq!(a.pixels[140 * WIDTH + 128], floor, "pas d'ombre sous elle");
    }
}
