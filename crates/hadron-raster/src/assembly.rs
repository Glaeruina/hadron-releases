//! De « un sommet transformé » à « un polygone rangé » : la partie de la puce qui regroupe les
//! sommets en polygones, rejette les faces vues de dos, coupe ce qui dépasse du champ de vision
//! et range le reste dans la mémoire des polygones `[DS]`.
//!
//! Image : la puce géométrique envoie les sommets un par un, comme des perles sur un fil. Le
//! mode choisi par `BEGIN_VTXS` dit comment les grouper : par 3 (triangles), par 4
//! (quadrilatères), ou en bande (chaque nouveau sommet, ou chaque nouvelle paire, fait un
//! polygone avec les précédents). Pour chaque polygone complet, la puce :
//! 1. regarde de quel côté on le voit (endroit ou envers) et le jette si ce côté n'est pas
//!    demandé (bits 6 et 7 de `POLYGON_ATTR`) ;
//! 2. dans une bande, reprend les deux sommets qu'il partage avec le polygone d'avant (déjà
//!    rangés : pas besoin de les ranger deux fois) ;
//! 3. le coupe contre les six faces du volume de vue (une boîte : `-w ≤ x, y, z ≤ w`), comme
//!    on coupe un morceau de papier qui dépasse d'un cadre : les coins dehors sont remplacés
//!    par des coins neufs posés sur le bord, avec couleur et coordonnées de texture fondues ;
//! 4. le jette s'il ne reste rien, si la mémoire est pleine (2048 polygones, 6144 sommets) ou
//!    s'il n'occupe qu'un seul point très loin ;
//! 5. pose ses coins à l'écran ([`crate::screen`]) et le range ([`Polygon::new`]).
//!
//! Règles `[DS][SOURCE melonDS]` (copie de BizHawk 2.11.1, `GPU3D::SubmitVertex`,
//! `SubmitPolygon`, `ClipPolygon`, `ClipAgainstPlane`, `ClipSegment`, `ClipCoordsEqual`), écrites
//! en nos mots, avec ses arrondis ; ADR-0012 (code dérivé de melonDS). La façon dont la vraie
//! puce rejette les faces et coupe les polygones n'est pas connue au bit près (melonDS le note
//! lui-même : « wild guess » pour la normalisation de la normale) : c'est la copie de BizHawk
//! qui fait foi pour nos captures. Vérifié contre la table des polygones de melonDS
//! (`hadron-client/tests/polygon_assembly.rs`).

use crate::polygon::{Attributes, Polygon, Vertex, final_color};
use crate::screen::{ScreenPoint, Viewport, depths, place};

/// Le plus grand nombre de polygones rangés par image (mémoire des polygones de la puce)
/// `[DS][SOURCE GBATEK, melonDS]`.
pub const MAX_POLYGONS: usize = 2048;
/// Le plus grand nombre de sommets rangés par image (mémoire des sommets)
/// `[DS][SOURCE GBATEK, melonDS]`.
pub const MAX_STORED_VERTICES: usize = 6144;

/// Le mode de `BEGIN_VTXS` (bits 0 et 1 du paramètre) `[DS][SOURCE GBATEK]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Par 3 sommets.
    #[default]
    Triangles,
    /// Par 4 sommets.
    Quads,
    /// Bande de triangles : chaque nouveau sommet fait un triangle avec les deux d'avant.
    TriangleStrip,
    /// Bande de quadrilatères : chaque nouvelle paire fait un quadrilatère avec la paire d'avant.
    QuadStrip,
}

impl Mode {
    /// Le mode à partir du paramètre de `BEGIN_VTXS` (seuls les bits 0 et 1 comptent).
    pub fn from_bits(bits: u32) -> Self {
        match bits & 3 {
            0 => Self::Triangles,
            1 => Self::Quads,
            2 => Self::TriangleStrip,
            _ => Self::QuadStrip,
        }
    }

    /// Le nombre de coins d'un polygone de ce mode avant la découpe.
    fn corners(self) -> usize {
        match self {
            Self::Triangles | Self::TriangleStrip => 3,
            Self::Quads | Self::QuadStrip => 4,
        }
    }

    fn is_strip(self) -> bool {
        matches!(self, Self::TriangleStrip | Self::QuadStrip)
    }
}

/// Un sommet tel que la puce le garde entre son envoi et le rangement de son polygone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipVertex {
    /// La position après la matrice de découpe (x, y, z, w). Une fois rangé, w ne garde que
    /// ses 24 bits du bas (comme la puce).
    pub clip: [i32; 4],
    /// La couleur avec 12 bits de fraction : `(c << 12) + 0xFFF` pour la couleur `c` sur 5
    /// bits du sommet envoyé (`SubmitVertex`) ; fondue à la découpe, puis ses 12 bits du bas
    /// remis à `0xFFF`.
    pub color: [i32; 3],
    /// Les coordonnées de texture s et t (12.4).
    pub tex: [i16; 2],
    /// Un coin neuf, posé par la découpe sur un bord du volume de vue.
    pub clipped: bool,
    /// La place à l'écran (remplie au rangement).
    pub screen: ScreenPoint,
    /// Le rang du sommet dans la mémoire des sommets de l'image (rempli au rangement) : deux
    /// polygones d'une bande qui partagent un sommet y ont le même rang.
    pub slot: usize,
}

impl ChipVertex {
    /// Un sommet tout juste envoyé : couleur 5 bits étirée, pas encore placé.
    fn sent(clip: [i32; 4], color: [u8; 3], tex: [i16; 2]) -> Self {
        Self {
            clip,
            color: color.map(|c| (i32::from(c) << 12) + 0xFFF),
            tex,
            clipped: false,
            screen: ScreenPoint {
                x: 0,
                y: 0,
                fine: [0, 0],
            },
            slot: 0,
        }
    }

    /// La couleur sur 5 bits par canal (le `Color >> 12` de melonDS).
    pub fn color5(&self) -> [i32; 3] {
        self.color.map(|c| c >> 12)
    }
}

/// Un ordre reçu par la puce, gardé pour être rejoué (les images intermédiaires, 13.5).
///
/// Image : le carnet où la puce note, dans l'ordre, chaque « on commence un groupe » et chaque
/// perle du fil, avec les réglages en vigueur à ce moment-là. Rejouer le carnet dans une puce
/// neuve refait exactement les mêmes polygones ; le rejouer avec des perles déplacées fait
/// l'image d'entre deux tours (les faces jetées et la découpe refaites).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// `BEGIN_VTXS`, avec le `POLYGON_ATTR` qu'il recopie.
    Begin { mode: Mode, attr: u32 },
    /// Un sommet, avec la texture et la palette en vigueur (lues au rangement du polygone).
    Vertex {
        clip: [i32; 4],
        color: [u8; 3],
        tex: [i16; 2],
        tex_param: u32,
        tex_palette: u32,
    },
}

/// Un polygone rangé, avec ce que la puce sait de ses coins en plus de ce que le dessin emploie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembled {
    /// Le polygone prêt à dessiner.
    pub polygon: Polygon,
    /// Ses coins, dans le même ordre que `polygon.vertices`.
    pub vertices: Vec<ChipVertex>,
    /// Un triangle dont deux coins ont la même position après découpe (melonDS le note pour
    /// son rendu sur carte graphique, son « type 1 » ; sans effet sur le rendu logiciel).
    pub line: bool,
}

/// L'assembleur : reçoit les commandes dans l'ordre et range les polygones d'une image.
///
/// Les réglages publics sont ceux que la puce lit au moment voulu : `polygon_attr` (la valeur
/// en attente, recopiée par [`Self::begin`] seulement, comme `BEGIN_VTXS`), `tex_param` et
/// `tex_palette` (lus au rangement de chaque polygone), `w_buffer` (bit 1 du dernier
/// `SWAP_BUFFERS`), `zero_dot_w_limit` (registre `0x04000610`).
#[derive(Clone, Debug)]
pub struct Assembler {
    pub viewport: Viewport,
    pub polygon_attr: u32,
    pub tex_param: u32,
    pub tex_palette: u32,
    pub w_buffer: bool,
    pub zero_dot_w_limit: u32,
    /// Sans les limites de la mémoire de la puce ([`MAX_POLYGONS`], [`MAX_STORED_VERTICES`]) : pour
    /// les améliorations PC qui envoient plus que la console ; faux, la puce.
    pub unlimited: bool,
    /// Le mode et le `POLYGON_ATTR` pris par le dernier `BEGIN_VTXS`.
    mode: Mode,
    current_attr: u32,
    /// Les sommets du polygone en cours (le `TempVertexBuffer` de melonDS).
    pending: [ChipVertex; 4],
    in_polygon: usize,
    /// Les polygones formés depuis le dernier `BEGIN_VTXS`, rangés ou jetés.
    consecutive: u32,
    /// Le dernier polygone rangé de la bande en cours (son rang dans `polygons`).
    last_strip: Option<usize>,
    polygons: Vec<Assembled>,
    stored_vertices: usize,
    overflow: bool,
    /// Les sommets reçus depuis le début de l'image (`VTX_…`), rangés ou non : le flux du jeu
    /// avant les faces jetées et la découpe (EXP-075).
    sent: usize,
    /// Le carnet des ordres reçus depuis le début de l'image ([`Sent`]).
    stream: Vec<Sent>,
}

impl Assembler {
    /// Un assembleur vide pour une image, avec le cadre de l'écran `viewport`. Réglages de
    /// départ : tout à 0, tampon W éteint, limite « point unique » à `0xFFFFFF` (valeur de
    /// melonDS au démarrage : avec elle, aucun polygone n'est jamais jeté pour cette raison).
    pub fn new(viewport: Viewport) -> Self {
        Self {
            viewport,
            polygon_attr: 0,
            tex_param: 0,
            tex_palette: 0,
            w_buffer: false,
            zero_dot_w_limit: 0x00FF_FFFF,
            unlimited: false,
            mode: Mode::Triangles,
            current_attr: 0,
            pending: [ChipVertex::sent([0; 4], [0; 3], [0; 2]); 4],
            in_polygon: 0,
            consecutive: 0,
            last_strip: None,
            polygons: Vec::new(),
            stored_vertices: 0,
            overflow: false,
            sent: 0,
            stream: Vec::new(),
        }
    }

    /// `BEGIN_VTXS` : un nouveau groupe de sommets. Le `POLYGON_ATTR` en attente devient celui
    /// des polygones à venir ; la bande précédente est oubliée.
    pub fn begin(&mut self, mode: Mode) {
        self.stream.push(Sent::Begin {
            mode,
            attr: self.polygon_attr,
        });
        self.mode = mode;
        self.in_polygon = 0;
        self.consecutive = 0;
        self.last_strip = None;
        self.current_attr = self.polygon_attr;
    }

    /// Un sommet : sa position après la matrice de découpe, sa couleur sur 5 bits par canal
    /// (celle de la lumière, ou de `COLOR`), ses coordonnées de texture (12.4).
    ///
    /// Image des bandes : la puce garde les derniers sommets dans un petit tiroir. Dans une
    /// bande de triangles, un triangle sur deux aurait l'envers tourné vers nous si on prenait
    /// ses sommets dans l'ordre ; la puce échange donc les deux premiers du tiroir pour ces
    /// triangles-là. Dans une bande de quadrilatères, les deux derniers sommets sont échangés
    /// (la paire arrive « en Z », le quadrilatère se parcourt en rond) `[DS][SOURCE melonDS]`.
    pub fn vertex(&mut self, clip: [i32; 4], color: [u8; 3], tex: [i16; 2]) {
        self.stream.push(Sent::Vertex {
            clip,
            color,
            tex,
            tex_param: self.tex_param,
            tex_palette: self.tex_palette,
        });
        self.sent += 1;
        self.pending[self.in_polygon] = ChipVertex::sent(clip, color, tex);
        self.in_polygon += 1;
        match self.mode {
            Mode::Triangles | Mode::Quads => {
                if self.in_polygon == self.mode.corners() {
                    self.in_polygon = 0;
                    self.submit();
                }
            }
            Mode::TriangleStrip => {
                if self.consecutive & 1 == 1 {
                    // Triangle impair : (b, a, c) au lieu de (a, b, c).
                    self.pending.swap(0, 1);
                    self.in_polygon = 2;
                    self.submit();
                    // Le tiroir garde (b, c) pour le suivant.
                    self.pending[1] = self.pending[2];
                } else if self.in_polygon == 3 {
                    self.in_polygon = 2;
                    self.submit();
                    // Le tiroir glisse d'un cran : (b, c).
                    self.pending[0] = self.pending[1];
                    self.pending[1] = self.pending[2];
                }
            }
            Mode::QuadStrip => {
                if self.in_polygon == 4 {
                    // (a, b, c, d) devient (a, b, d, c) : on fait le tour du quadrilatère.
                    self.pending.swap(2, 3);
                    self.in_polygon = 2;
                    self.submit();
                    // La paire (c, d) devient le début du suivant.
                    self.pending[0] = self.pending[3];
                    self.pending[1] = self.pending[2];
                }
            }
        }
    }

    /// Les polygones rangés, dans l'ordre d'envoi.
    pub fn polygons(&self) -> &[Assembled] {
        &self.polygons
    }

    /// Les polygones prêts à dessiner, dans l'ordre d'envoi.
    pub fn into_polygons(self) -> Vec<Polygon> {
        self.polygons.into_iter().map(|a| a.polygon).collect()
    }

    /// Le nombre de sommets rangés dans la mémoire des sommets.
    pub fn stored_vertices(&self) -> usize {
        self.stored_vertices
    }

    /// Les sommets reçus depuis le début de l'image, rangés ou non (EXP-075).
    pub fn sent_vertices(&self) -> usize {
        self.sent
    }

    /// Le carnet des ordres reçus depuis le début de l'image.
    pub fn stream(&self) -> &[Sent] {
        &self.stream
    }

    /// Rejoue un ordre du carnet : les réglages qu'il porte, puis l'ordre lui-même.
    pub fn replay(&mut self, sent: &Sent) {
        match *sent {
            Sent::Begin { mode, attr } => {
                self.polygon_attr = attr;
                self.begin(mode);
            }
            Sent::Vertex {
                clip,
                color,
                tex,
                tex_param,
                tex_palette,
            } => {
                self.tex_param = tex_param;
                self.tex_palette = tex_palette;
                self.vertex(clip, color, tex);
            }
        }
    }

    /// Un polygone a été jeté faute de place (bit 13 de `DISP3DCNT` mis par la puce).
    pub fn overflowed(&self) -> bool {
        self.overflow
    }

    /// Un polygone complet dans le tiroir : faces, partage, découpe, rangement
    /// (`SubmitPolygon`). Que le polygone soit rangé ou jeté, il compte dans `consecutive`.
    fn submit(&mut self) {
        self.try_store();
        self.consecutive += 1;
    }

    fn try_store(&mut self) {
        let mode = self.mode;
        let corners = mode.corners();
        let attr = self.current_attr;

        // 1. Les faces. Image : on regarde si les coins tournent dans un sens ou dans l'autre,
        //    vus de l'œil. Détail : une normale tirée de (x, y, w) des trois premiers coins,
        //    ramenée sur 32 bits par décalages de 4 bits, puis son produit avec le coin 1 ;
        //    négatif = endroit (bit 7 exigé), positif = envers (bit 6 exigé), nul = toujours
        //    gardé. Le 4ᵉ coin d'un quadrilatère n'y prend pas part.
        let dot = facing_dot(
            self.pending[0].clip,
            self.pending[1].clip,
            self.pending[2].clip,
        );
        let facing_view = dot <= 0;
        if (dot < 0 && attr & (1 << 7) == 0) || (dot > 0 && attr & (1 << 6) == 0) {
            self.last_strip = None;
            return;
        }

        // 2. Le partage dans une bande : les deux coins communs avec le polygone d'avant, s'il
        //    a gardé sa forme (3 ou 4 coins) et si ces deux coins ne sont pas des coins neufs
        //    de découpe. Triangle impair : coins 2 et 1 du précédent ; pair : 0 et 2 ;
        //    quadrilatère : 3 et 2.
        let mut start = 0;
        let mut last_len = 0;
        let mut vertices: Vec<ChipVertex> = Vec::with_capacity(10);
        if mode.is_strip()
            && let Some(last) = self.last_strip
        {
            let (id0, id1, len) = match mode {
                Mode::TriangleStrip if self.consecutive & 1 == 1 => (2, 1, 3),
                Mode::TriangleStrip => (0, 2, 3),
                _ => (3, 2, 4),
            };
            last_len = len;
            let previous = &self.polygons[last].vertices;
            if previous.len() == len && !previous[id0].clipped && !previous[id1].clipped {
                vertices.push(previous[id0]);
                vertices.push(previous[id1]);
                start = 2;
            }
        }
        vertices.extend_from_slice(&self.pending[start..corners]);

        // Les « lignes » de melonDS : un triangle dont deux coins coïncident.
        let same = |a: &ChipVertex, b: &ChipVertex| a.clip == b.clip;
        let line = corners == 3
            && (same(&vertices[0], &vertices[1])
                || same(&vertices[0], &vertices[2])
                || same(&vertices[1], &vertices[2]));

        // 3. La découpe ; rien ne reste : le polygone est jeté.
        let mut vertices = clip_polygon(vertices, start, attr & (1 << 12) != 0);
        if vertices.is_empty() {
            self.last_strip = None;
            return;
        }

        // 4. La place en mémoire (compte large : les coins partagés y sont comptés aussi).
        let full = self.polygons.len() >= MAX_POLYGONS
            || self.stored_vertices + vertices.len() > MAX_STORED_VERTICES;
        if full && !self.unlimited {
            self.last_strip = None;
            self.overflow = true;
            return;
        }

        // 5. La place à l'écran des coins nouveaux (les coins partagés ont gardé la leur) ;
        //    w ne garde que ses 24 bits du bas.
        for v in &mut vertices[start..] {
            v.clip[3] &= 0x00FF_FFFF;
            v.screen = place(v.clip, &self.viewport);
        }

        // Un seul point à l'écran, tous les coins plus loin que la limite : jeté, sauf si le
        //    bit 13 (« points ») le garde.
        if attr & (1 << 13) == 0 {
            let first = vertices[0].screen;
            let zero_dot = vertices.iter().all(|v| {
                v.screen.x == first.x
                    && v.screen.y == first.y
                    && v.clip[3] as u32 > self.zero_dot_w_limit
            });
            if zero_dot {
                self.last_strip = None;
                return;
            }
        }

        // 6. Le rangement. Coins partagés : même rang en mémoire si le polygone a gardé sa
        //    forme, sinon recopiés à neuf (deux rangs de plus).
        if start > 0 && vertices.len() != last_len {
            for v in &mut vertices[..start] {
                v.slot = self.stored_vertices;
                self.stored_vertices += 1;
            }
        }
        for v in &mut vertices[start..] {
            v.slot = self.stored_vertices;
            self.stored_vertices += 1;
        }

        let clips: Vec<[i32; 4]> = vertices.iter().map(|v| v.clip).collect();
        let drawn: Vec<Vertex> = vertices
            .iter()
            .zip(depths(&clips, self.w_buffer))
            .map(|(v, d)| Vertex {
                x: v.screen.x as i32,
                y: v.screen.y as i32,
                color: v.color5().map(final_color),
                tex: v.tex,
                z: d.z as i32,
                w: d.w as i32,
            })
            .collect();
        let zero_w = vertices.iter().any(|v| v.clip[3] == 0);
        let a = Attributes {
            attr,
            tex_param: self.tex_param,
            tex_palette: self.tex_palette,
            facing_view,
            w_buffer: self.w_buffer,
        };
        self.polygons.push(Assembled {
            polygon: Polygon::new(a, drawn, zero_w),
            vertices,
            line,
        });
        self.last_strip = mode.is_strip().then_some(self.polygons.len() - 1);
    }
}

/// Le produit qui dit de quel côté on voit le triangle (v0, v1, v2) (positions après
/// découpe) : négatif = endroit, positif = envers, nul = sur la tranche.
///
/// Image : la normale du triangle est une flèche plantée dedans ; on regarde si elle pointe
/// vers l'œil ou à l'opposé. Détail `[DS][SOURCE melonDS]` : la normale vient des écarts
/// `v0 − v1` et `v2 − v1` sur (x, y, w) (z ne sert pas), en 64 bits ; tant que l'une de ses
/// trois composantes ne tient pas sur 32 bits signés, les trois perdent 4 bits (décalage
/// arithmétique) ; puis produit avec (x, y, w) de v1. Les débordements de 64 bits se replient
/// (comme le C de melonDS en pratique).
fn facing_dot(v0: [i32; 4], v1: [i32; 4], v2: [i32; 4]) -> i64 {
    // L'écart de deux coordonnées : soustraction sur 32 bits (repliée), puis 64 bits.
    let d = |a: i32, b: i32| i64::from(a.wrapping_sub(b));
    let cross =
        |a0: i64, b1: i64, a1: i64, b0: i64| a0.wrapping_mul(b1).wrapping_sub(a1.wrapping_mul(b0));
    let (x0, y0, w0) = (d(v0[0], v1[0]), d(v0[1], v1[1]), d(v0[3], v1[3]));
    let (x2, y2, w2) = (d(v2[0], v1[0]), d(v2[1], v1[1]), d(v2[3], v1[3]));
    let mut n = [
        cross(y0, w2, w0, y2),
        cross(w0, x2, x0, w2),
        cross(x0, y2, y0, x2),
    ];
    // « Tient sur 32 bits signés » : les bits 31 à 63 sont tous égaux au signe.
    let fits = |v: i64| (v >> 31) ^ (v >> 63) == 0;
    while !n.iter().all(|&v| fits(v)) {
        n = n.map(|v| v >> 4);
    }
    i64::from(v1[0])
        .wrapping_mul(n[0])
        .wrapping_add(i64::from(v1[1]).wrapping_mul(n[1]))
        .wrapping_add(i64::from(v1[3]).wrapping_mul(n[2]))
}

/// La découpe d'un polygone contre le volume de vue (`ClipPolygon`) : plans z, puis y, puis x
/// (l'ordre de melonDS, qui note que la vraie puce traite y avant x). Les `start` premiers
/// coins (partagés avec le polygone d'avant d'une bande, déjà dans la boîte) ne sont pas
/// examinés. `far_cut` : bit 12 de `POLYGON_ATTR` (un polygone qui dépasse le plan lointain est
/// coupé ; sinon il est jeté entier). Rend une liste vide si le polygone est jeté.
///
/// Un polygone de bande (`start` = 2) qui dépasse le plan lointain n'est pas jeté : le plan z
/// rend 0 coin, mais les plans y et x comptent à partir de `start` et rendent les deux coins
/// repris ; le polygone est rangé avec ces deux coins seulement, un trait `[DS][SOURCE
/// melonDS : ClipPolygon ; CONFIRMÉ EXP-067 G6 : polygone de 2 coins relevé dans la puce]`.
fn clip_polygon(vertices: Vec<ChipVertex>, start: usize, far_cut: bool) -> Vec<ChipVertex> {
    let reused = vertices[..start.min(vertices.len())].to_vec();
    let mut v = vertices;
    for axis in [2, 1, 0] {
        v = clip_against_plane(&v, start, axis, far_cut);
        if v.is_empty() {
            // 0 coin : les plans suivants repartent des coins repris (`vertices[0..start]`
            // de melonDS, intacts), en les comptant d'office.
            v = reused.clone();
        }
    }
    v
}

/// La découpe contre les deux plans d'un axe (`ClipAgainstPlane`) : d'abord `coordonnée ≤ w`,
/// puis `coordonnée ≥ −w`.
///
/// Image : on fait le tour du polygone. Un coin dans la boîte est gardé. Un coin dehors est
/// remplacé par un coin neuf sur chaque arête qui le relie à un voisin resté dedans (zéro, un
/// ou deux coins neufs). Détail `[DS][SOURCE melonDS]` : le tour commence à `start` ; le
/// voisin d'avant du coin 0 est le dernier, le voisin d'après du dernier est le coin 0 ; la
/// première passe lit la liste d'entrée, la seconde la liste de la première passe. À la fin,
/// les 12 bits du bas de chaque couleur sont remis à `0xFFF` (tous les coins, même ceux qui
/// n'ont pas bougé : sans effet sur eux).
///
/// Notre écart, sans effet sur un polygone plan et convexe : melonDS range les coins dans un
/// tableau de 10 cases, qu'un polygone tordu pourrait faire déborder ; ici la liste grandit.
fn clip_against_plane(
    vertices: &[ChipVertex],
    start: usize,
    axis: usize,
    far_cut: bool,
) -> Vec<ChipVertex> {
    // Une passe : `outside` dit si un coin est dehors, `plane` le côté (+1 ou −1).
    let pass = |list: &[ChipVertex], plane: i32| -> Option<Vec<ChipVertex>> {
        let outside = |v: &ChipVertex| {
            if plane > 0 {
                v.clip[axis] > v.clip[3]
            } else {
                v.clip[axis] < v.clip[3].wrapping_neg()
            }
        };
        let n = list.len();
        let mut out: Vec<ChipVertex> = list[..start.min(n)].to_vec();
        for i in start..n {
            let v = list[i];
            if !outside(&v) {
                out.push(v);
                continue;
            }
            // Le plan lointain sans le bit 12 : tout le polygone est jeté.
            if axis == 2 && plane > 0 && !far_cut {
                return None;
            }
            let prev = list[if i == 0 { n - 1 } else { i - 1 }];
            if !outside(&prev) {
                out.push(clip_segment(axis, plane, &v, &prev));
            }
            let next = list[if i + 1 >= n { 0 } else { i + 1 }];
            if !outside(&next) {
                out.push(clip_segment(axis, plane, &v, &next));
            }
        }
        Some(out)
    };
    let Some(first) = pass(vertices, 1) else {
        return Vec::new();
    };
    let Some(mut second) = pass(&first, -1) else {
        return Vec::new();
    };
    for v in &mut second {
        v.color = v.color.map(|c| (c & !0xFFF) + 0xFFF);
    }
    second
}

/// Le coin neuf posé sur le plan `plane · w` de l'axe `axis`, entre le coin dehors `out` et
/// le coin dedans `inside` (`ClipSegment`).
///
/// Image : on glisse le long de l'arête depuis le coin dehors jusqu'au bord ; la fraction du
/// chemin parcouru sert à fondre tout le reste (position, couleur, texture). Détail
/// `[DS][SOURCE melonDS]` : `num = w_out − plane · c_out` (32 bits, puis 64),
/// `den = num − (w_in − plane · c_in)` (gardé sur 32 bits signés) ; chaque valeur devient
/// `a + ((b − a) · num) / den` (a du coin dehors, b du coin dedans ; division entière vers
/// zéro, en 64 bits ; coordonnées de texture recoupées à 16 bits) ; puis la coordonnée de
/// l'axe est mise exactement à `plane · w`. Le coin est marqué coupé.
fn clip_segment(axis: usize, plane: i32, out: &ChipVertex, inside: &ChipVertex) -> ChipVertex {
    let side = |v: &ChipVertex| v.clip[3].wrapping_sub(plane.wrapping_mul(v.clip[axis]));
    let num = i64::from(side(out));
    let den = i64::from(num.wrapping_sub(i64::from(side(inside))) as i32);
    // La fraction appliquée à un écart. Un dénominateur nul ne se produit pas pour un coin
    // dehors et un coin dedans ; notre garde rend alors 0 (le C de melonDS planterait).
    let part = |delta: i64| delta.wrapping_mul(num).checked_div(den).unwrap_or(0);
    let lerp32 = |a: i32, b: i32| (i64::from(a) + part(i64::from(b.wrapping_sub(a)))) as i32;
    let lerp16 = |a: i16, b: i16| (i64::from(a) + part(i64::from(b) - i64::from(a))) as i16;

    // Toutes les coordonnées fondues (celle de l'axe aussi, aussitôt remplacée par `plane · w`).
    let mut clip: [i32; 4] = std::array::from_fn(|c| lerp32(out.clip[c], inside.clip[c]));
    clip[axis] = plane.wrapping_mul(clip[3]);
    ChipVertex {
        clip,
        color: std::array::from_fn(|c| lerp32(out.color[c], inside.color[c])),
        tex: [
            lerp16(out.tex[0], inside.tex[0]),
            lerp16(out.tex[1], inside.tex[1]),
        ],
        clipped: true,
        // Place et rang : remplis au rangement.
        screen: out.screen,
        slot: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Endroit seul (bit 7), opaque, coupe au plan lointain (bit 12) : `001F1080`.
    const FRONT: u32 = 0x001F_1080;
    /// Les deux faces (bits 6 et 7).
    const BOTH: u32 = 0x001F_10C0;
    const W: i32 = 4096;

    fn assembler(attr: u32) -> Assembler {
        let mut a = Assembler::new(Viewport::full());
        a.polygon_attr = attr;
        a.w_buffer = true;
        a
    }

    /// Un sommet à (x, y) dans la boîte, w = 4096 (z au milieu).
    fn at(x: i32, y: i32) -> [i32; 4] {
        [x, y, 0, W]
    }

    #[test]
    fn the_replayed_stream_makes_the_same_polygons() {
        // Une bande de triangles, des faces des deux côtés, un sommet hors du cadre (découpe),
        // une texture qui change entre deux groupes.
        let mut a = assembler(BOTH);
        a.tex_param = 7;
        a.begin(Mode::TriangleStrip);
        for p in [
            at(0, 0),
            at(1000, 0),
            at(0, 1000),
            at(9000, 1000),
            at(0, 2000),
        ] {
            a.vertex(p, [31, 10, 0], [16, 32]);
        }
        a.polygon_attr = FRONT;
        a.tex_param = 9;
        a.begin(Mode::Quads);
        for p in [at(0, 0), at(0, 500), at(500, 500), at(500, 0)] {
            a.vertex(p, [1, 2, 3], [0; 2]);
        }
        let mut b = assembler(0);
        for sent in a.stream() {
            b.replay(sent);
        }
        assert!(a.polygons().len() > 2);
        assert_eq!(a.polygons(), b.polygons());
        assert_eq!(a.stream(), b.stream());
    }

    #[test]
    fn a_face_seen_from_behind_is_dropped() {
        // Dans le repère de découpe (y vers le haut) : (droite, centre, haut) tourne dans le
        // sens des aiguilles d'une montre : l'envers, jeté avec le bit 7 seul.
        let mut a = assembler(FRONT);
        a.begin(Mode::Triangles);
        for p in [at(1000, 0), at(0, 0), at(0, 1000)] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        assert!(a.polygons().is_empty());
        // Le même triangle dans l'autre sens : l'endroit, gardé et vu de face.
        for p in [at(0, 1000), at(0, 0), at(1000, 0)] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        assert_eq!(a.polygons().len(), 1);
        assert!(a.polygons()[0].polygon.facing_view);
        // Avec les deux faces, l'envers est gardé, marqué « pas vu de face ».
        let mut a = assembler(BOTH);
        a.begin(Mode::Triangles);
        for p in [at(1000, 0), at(0, 0), at(0, 1000)] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        assert!(!a.polygons()[0].polygon.facing_view);
    }

    #[test]
    fn the_normal_is_brought_to_32_bits() {
        // Un triangle immense : la normale dépasse 32 bits, le sens reste celui du petit.
        let big = 1 << 28;
        let small = facing_dot(at(0, 1000), at(0, 0), at(1000, 0));
        let large = facing_dot([0, big, 0, big], [0, 0, 0, big], [big, 0, 0, big]);
        assert!(small < 0 && large < 0);
    }

    #[test]
    fn a_triangle_strip_swaps_every_other_triangle_and_shares_corners() {
        // Une bande de 4 sommets en zigzag : (0, 1, 2) puis (2, 1, 3), tous deux à l'endroit.
        let mut a = assembler(FRONT);
        a.begin(Mode::TriangleStrip);
        let points = [at(0, 0), at(0, -1000), at(1000, 0), at(1000, -1000)];
        for (i, p) in points.iter().enumerate() {
            a.vertex(*p, [31; 3], [i as i16 * 16, 0]);
        }
        let polys = a.polygons();
        assert_eq!(polys.len(), 2);
        let order = |p: &Assembled| p.vertices.iter().map(|v| v.tex[0] / 16).collect::<Vec<_>>();
        assert_eq!(order(&polys[0]), [0, 1, 2]);
        assert_eq!(order(&polys[1]), [2, 1, 3]);
        // Les coins 2 et 1 sont partagés : même rang en mémoire, 4 sommets rangés en tout.
        assert_eq!(polys[1].vertices[0].slot, polys[0].vertices[2].slot);
        assert_eq!(polys[1].vertices[1].slot, polys[0].vertices[1].slot);
        assert_eq!(a.stored_vertices(), 4);
    }

    #[test]
    fn a_quad_strip_goes_round_each_quad() {
        // Paires (0, 1), (2, 3), (4, 5) : quadrilatères (0, 1, 3, 2) et (2, 3, 5, 4).
        let mut a = assembler(BOTH);
        a.begin(Mode::QuadStrip);
        for i in 0..6 {
            let p = at((i / 2) * 1000, -(i % 2) * 1000);
            a.vertex(p, [31; 3], [i as i16, 0]);
        }
        let polys = a.polygons();
        let order = |p: &Assembled| p.vertices.iter().map(|v| v.tex[0]).collect::<Vec<_>>();
        assert_eq!(order(&polys[0]), [0, 1, 3, 2]);
        assert_eq!(order(&polys[1]), [2, 3, 5, 4]);
        assert_eq!(a.stored_vertices(), 6);
    }

    #[test]
    fn a_triangle_past_the_right_edge_is_cut() {
        // Coin 1 à x = 2w (hors de la boîte à droite), les deux autres dedans : le coin dehors
        // est remplacé par deux coins neufs sur le plan x = w.
        let mut a = assembler(BOTH);
        a.begin(Mode::Triangles);
        a.vertex(at(0, 0), [0, 0, 0], [0, 0]);
        a.vertex(at(2 * W, 0), [31, 31, 31], [256, 256]);
        a.vertex(at(0, W / 2), [0, 0, 0], [0, 0]);
        let p = &a.polygons()[0];
        assert_eq!(p.vertices.len(), 4);
        let clipped: Vec<&ChipVertex> = p.vertices.iter().filter(|v| v.clipped).collect();
        assert_eq!(clipped.len(), 2);
        for v in &clipped {
            assert_eq!(v.clip[0], v.clip[3], "posé sur le plan x = w");
            // À mi-chemin : (31 · 4096 + 0xFFF + 0xFFF) / 2 = 16,5 · 4096, soit la couleur 16
            // (fraction remise à 0xFFF) ; texture 128.
            assert_eq!(v.color5(), [16; 3]);
            assert_eq!(v.color[0] & 0xFFF, 0xFFF);
            assert_eq!(v.tex, [128, 128]);
            assert_eq!(v.screen.x, 256, "le bord droit de l'écran");
        }
        // Le premier coin neuf vient de l'arête vers le coin d'avant (0), le second de celle
        // vers le coin d'après (2) : y = 0 puis y = w/4.
        assert_eq!((clipped[0].clip[1], clipped[1].clip[1]), (0, W / 4));
        // Le triangle suivant d'une bande ne reprendrait pas ces coins : ils sont coupés.
    }

    #[test]
    fn a_strip_does_not_share_cut_corners() {
        // Premier triangle coupé (4 coins) : le second (lui aussi coupé) ne reprend rien,
        // ses coins sont tous rangés à neuf.
        let mut a = assembler(BOTH);
        a.begin(Mode::TriangleStrip);
        a.vertex(at(0, 0), [31; 3], [0; 2]);
        a.vertex(at(2 * W, 0), [31; 3], [0; 2]);
        a.vertex(at(0, W / 2), [31; 3], [0; 2]);
        a.vertex(at(W / 2, W / 2), [31; 3], [0; 2]);
        let polys = a.polygons();
        assert_eq!((polys[0].vertices.len(), polys[1].vertices.len()), (4, 4));
        assert_eq!(a.stored_vertices(), 8);
        let slots: Vec<usize> = polys[1].vertices.iter().map(|v| v.slot).collect();
        assert_eq!(slots, [4, 5, 6, 7]);
    }

    #[test]
    fn the_far_plane_drops_or_cuts() {
        let tri = |a: &mut Assembler| {
            a.begin(Mode::Triangles);
            a.vertex([0, 0, 0, W], [31; 3], [0; 2]);
            a.vertex([W / 2, 0, 2 * W, W], [31; 3], [0; 2]);
            a.vertex([0, W / 2, 0, W], [31; 3], [0; 2]);
        };
        // Sans le bit 12 : jeté entier.
        let mut a = assembler(0x001F_00C0);
        tri(&mut a);
        assert!(a.polygons().is_empty());
        // Avec : coupé sur le plan z = w.
        let mut a = assembler(BOTH);
        tri(&mut a);
        let p = &a.polygons()[0];
        assert_eq!(p.vertices.len(), 4);
        assert!(
            p.vertices
                .iter()
                .filter(|v| v.clipped)
                .all(|v| v.clip[2] == v.clip[3])
        );
    }

    #[test]
    fn a_strip_past_the_far_plane_keeps_its_two_shared_corners() {
        // Une bande de quadrilatères sans le bit 12 : le second quadrilatère a ses deux coins
        // neufs au-delà du plan lointain. melonDS ne le jette pas : il garde les deux coins
        // repris du premier (recopiés à neuf, la forme a changé), un trait.
        let mut a = assembler(0x001F_00C0);
        a.begin(Mode::QuadStrip);
        for (i, p) in [
            at(0, 0),
            at(0, -1000),
            at(1000, 0),
            at(1000, -1000),
            [2000, 0, 2 * W, W],
            [2000, -1000, 2 * W, W],
        ]
        .into_iter()
        .enumerate()
        {
            a.vertex(p, [31; 3], [i as i16, 0]);
        }
        let polys = a.polygons();
        assert_eq!(polys.len(), 2);
        let order = |p: &Assembled| p.vertices.iter().map(|v| v.tex[0]).collect::<Vec<_>>();
        assert_eq!(order(&polys[1]), [2, 3]);
        assert_eq!(a.stored_vertices(), 6);
        assert!(!polys[1].polygon.degenerate, "dessiné en trait");
        // Sans bande (quadrilatère seul), le même dépassement jette le polygone.
        let mut a = assembler(0x001F_00C0);
        a.begin(Mode::Quads);
        for p in [
            at(0, 0),
            at(0, -1000),
            [2000, -1000, 2 * W, W],
            [2000, 0, 2 * W, W],
        ] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        assert!(a.polygons().is_empty());
    }

    #[test]
    fn nothing_left_after_cutting() {
        // Tout à gauche de la boîte : plus aucun coin.
        let mut a = assembler(BOTH);
        a.begin(Mode::Triangles);
        for p in [at(-3 * W, 0), at(-2 * W, 0), at(-3 * W, W / 2)] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        assert!(a.polygons().is_empty());
    }

    #[test]
    fn a_far_single_dot_is_dropped() {
        // Trois coins au même point de l'écran, w au-delà de la limite : jeté, sauf bit 13.
        let tri = |a: &mut Assembler| {
            a.begin(Mode::Triangles);
            a.vertex([0, 0, 0, 0x2000], [31; 3], [0; 2]);
            a.vertex([1, 0, 0, 0x2000], [31; 3], [0; 2]);
            a.vertex([0, -1, 0, 0x2000], [31; 3], [0; 2]);
        };
        let mut a = assembler(BOTH);
        a.zero_dot_w_limit = 0x1000;
        tri(&mut a);
        assert!(a.polygons().is_empty());
        let mut a = assembler(BOTH | (1 << 13));
        a.zero_dot_w_limit = 0x1000;
        tri(&mut a);
        assert_eq!(a.polygons().len(), 1);
        // Avec la limite de départ, jamais jeté.
        let mut a = assembler(BOTH);
        tri(&mut a);
        assert_eq!(a.polygons().len(), 1);
    }

    #[test]
    fn memory_limits() {
        // La puce, puis sans ses limites (les améliorations PC).
        for (unlimited, kept) in [(false, MAX_POLYGONS), (true, MAX_POLYGONS + 1)] {
            let mut a = assembler(BOTH);
            a.unlimited = unlimited;
            a.begin(Mode::Triangles);
            for _ in 0..MAX_POLYGONS + 1 {
                for p in [at(0, 1000), at(0, 0), at(1000, 0)] {
                    a.vertex(p, [31; 3], [0; 2]);
                }
            }
            assert_eq!(a.polygons().len(), kept);
            assert_eq!(a.overflowed(), !unlimited);
        }
    }

    #[test]
    fn begin_takes_the_pending_attributes() {
        // POLYGON_ATTR changé entre deux BEGIN_VTXS : pris au BEGIN suivant seulement.
        let mut a = assembler(BOTH);
        a.begin(Mode::Triangles);
        a.polygon_attr = 0x0000_00C0;
        for p in [at(0, 1000), at(0, 0), at(1000, 0)] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        a.begin(Mode::Triangles);
        for p in [at(0, 1000), at(0, 0), at(1000, 0)] {
            a.vertex(p, [31; 3], [0; 2]);
        }
        let attrs: Vec<u32> = a.polygons().iter().map(|p| p.polygon.attr).collect();
        assert_eq!(attrs, [BOTH, 0x0000_00C0]);
    }
}
