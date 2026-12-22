//! La carte du monde (Phase 13, amélioration PC ; maquettes `out/maquettes/monde/`, choix du
//! développeur du 2026-12-17) : ce qu'il faut pour la dessiner, calculé depuis la ROM.
//!
//! Image : on pose les cartes de l'aventure l'une contre l'autre comme les pièces d'un puzzle,
//! chacune collée à sa voisine par le passage qui les relie ; on regarde l'ensemble de loin, si
//! bien qu'un carré de `k × k` pixels du jeu devient un seul gros pixel (sa couleur la plus
//! fréquente). Là où l'image d'une carte est vide, le jeu montre sa mer (BG3) : on la met aussi.
//!
//! Rien ici ne dessine à l'écran (ADR-0001, ADR-0008) : le client compose les images d'une image
//! de mer à l'autre ([`RegionMap::paint`], [`WorldView::paint`]) et y pose ses icônes.
//!
//! Ce que le jeu dit, et que la carte reprend : la Marina, « quartier portuaire entouré par la
//! mer », à l'ouest ; le Mont Kazama, « le nord de Flancolline » ; l'île Encéphalon, rejointe en
//! croisière depuis le port de la Marina en une nuit (jours 15 et 19 à 20). Ce qu'il ne dit pas :
//! la direction et la distance de l'île ; elle est posée du côté de la mer, l'écart n'est pas à
//! l'échelle.

use hadron_formats::{Rgba, read_palette, read_screen, read_tiles, render_screen};
use hadron_rom::Rom;

use crate::{AssetError, MapEntry, load_map_grid, map_table, plain_file};

/// Un gros pixel des régions, en pixels du jeu de côté.
pub const REGION_K: usize = 3;
/// Un gros pixel de la vue du monde (deux fois plus loin).
pub const WORLD_K: usize = 6;

/// Les régions, dans l'ordre où L et R les parcourent après le monde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionId {
    Town,
    Island,
    Kazama,
}

impl RegionId {
    pub const ALL: [RegionId; 3] = [RegionId::Town, RegionId::Island, RegionId::Kazama];

    /// Les cartes de la région, la première servant d'origine.
    fn maps(self) -> Vec<String> {
        let list: &[&str] = match self {
            RegionId::Town => &[
                "all_map000",
                "all_map001",
                "all_map002",
                "all_map003",
                "all_map004",
                "all_map005",
            ],
            RegionId::Island => &["isle_map000", "isle_map001", "entrance_square"],
            // m_passage03, 04 et 05 : trois sentiers parallèles entre 02 et 06 ([`strip`]).
            RegionId::Kazama => &[
                "m_passage01",
                "m_passage02",
                "m_passage04",
                "m_passage03",
                "m_passage05",
                "m_passage06",
            ],
        };
        let mut out: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
        if self == RegionId::Island {
            for c in ["A", "B", "C", "D"] {
                for r in 1..=4 {
                    out.push(format!("jungle{c}{r}"));
                }
            }
            out.push("jungleE1".to_owned());
        }
        out
    }

    /// Hors des cartes : la mer jusqu'où ? Une île : partout ; la ville : à `TOWN_REACH` gros
    /// pixels du bord où une carte la montre ; la montagne : nulle part.
    pub fn reach(self) -> Option<u16> {
        match self {
            RegionId::Island => None,
            RegionId::Town => Some(20),
            RegionId::Kazama => Some(0),
        }
    }
}

/// Une carte posée dans sa région.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Le nom de fichier de la carte (celui de la table, `all_map001`).
    pub name: String,
    /// Le coin de son image dans le repère de la région (pixels du jeu).
    pub at: (i32, i32),
    /// Ses bornes de caméra dans sa propre image (`[x0, y0, x1, y1]`).
    pub bounds: [i32; 4],
}

/// Une porte vers un lieu hors de la région (une maison, une boutique, une autre région).
#[derive(Clone, Debug)]
pub struct Place {
    /// Le nom de fichier de la carte où elle mène.
    pub to: String,
    /// La carte qui la porte.
    pub from: String,
    /// Son centre, en gros pixels de la région.
    pub x: f32,
    pub y: f32,
}

/// Une région réduite : chaque gros pixel est dehors (0), terre (1) ou mer d'une carte (2).
#[derive(Clone, Debug)]
pub struct RegionMap {
    pub id: RegionId,
    pub k: usize,
    pub w: usize,
    pub h: usize,
    /// Le coin haut gauche, en pixels du jeu dans le repère de la région.
    pub origin: (i32, i32),
    pub tiles: Vec<Placed>,
    pub kind: Vec<u8>,
    /// La couleur de chaque gros pixel de terre.
    pub land: Vec<Rgba>,
    /// La carte (n° dans `tiles`) de chaque gros pixel ; [`NONE`] dehors.
    pub owner: Vec<u8>,
    pub places: Vec<Place>,
}

/// Un gros pixel hors de toute carte.
pub const NONE: u8 = u8::MAX;

/// La mer du jeu (`smap/sea.lz`, 8 écrans de 256 × 256 qui se relaient tous les 5 tours), dans
/// sa palette de jour, réduite de `k`.
#[derive(Clone, Debug)]
pub struct Sea {
    pub k: usize,
    /// Le côté d'une feuille réduite (256 / k).
    pub side: usize,
    pub frames: Vec<Vec<Rgba>>,
}

impl Sea {
    /// La couleur de la mer au gros pixel `(x, y)` (comptés depuis l'origine du jeu), image `n`.
    pub fn at(&self, n: usize, x: i32, y: i32) -> Rgba {
        let s = self.side as i32;
        let frame = &self.frames[n % self.frames.len()];
        frame[(y.rem_euclid(s) * s + x.rem_euclid(s)) as usize]
    }
}

/// La vue du monde : la ville et l'île, côte à côte, réduites de [`WORLD_K`].
#[derive(Clone, Debug)]
pub struct WorldView {
    pub w: usize,
    pub h: usize,
    /// Les coins de la ville et de l'île dans la vue (gros pixels).
    pub town_at: (usize, usize),
    pub island_at: (usize, usize),
    /// La route de la croisière (du quai de la Marina à la jetée de l'île), en gros pixels.
    pub route: Vec<(f32, f32)>,
    /// Le pied du sentier du Mont Kazama (le passage caché d'`all_map005`).
    pub kazama: (f32, f32),
    /// L'ellipse de l'inconnu autour de l'île : centre et rayons.
    pub unknown: [f32; 4],
}

/// Tout ce que la carte du monde montre.
#[derive(Clone, Debug)]
pub struct WorldMapArt {
    pub regions: Vec<RegionMap>,
    pub world: WorldView,
    pub sea: Sea,
    pub world_sea: Sea,
    /// Les régions réduites pour la vue du monde (la ville, l'île).
    pub world_town: RegionMap,
    pub world_island: RegionMap,
    /// Le nom de fichier de chaque carte de la table, par son n° (`Field::map`).
    pub files: Vec<String>,
}

/// La largeur de l'effacement du bord des cartes vers le noir (gros pixels).
const RIM: u16 = 10;
/// Jusqu'où la mer se prolonge hors des cartes dans la vue du monde (gros pixels).
const WORLD_REACH: u16 = 23;
/// La mer pleine autour de l'île découverte (gros pixels).
const ISLAND_RING: u16 = 7;
/// Le quai de la Marina et la jetée de l'île : une carte et un point de son image (pixels).
const TOWN_DOCK: (&str, i32, i32) = ("all_map001", 40, 330);
const ISLAND_DOCK: (&str, i32, i32) = ("isle_map000", 190, 470);
/// Un pixel de la vue du monde encore inconnu.
pub const UNKNOWN: Rgba = [13, 22, 34, 255];

impl WorldMapArt {
    /// Tout calculer depuis la ROM (≈ 30 images de carte rendues puis réduites).
    pub fn load(rom: &Rom) -> Result<Self, AssetError> {
        let table = map_table(rom)?;
        let mut cache = Pictures::default();
        let regions = RegionId::ALL
            .iter()
            .map(|&id| region(rom, &table, &mut cache, id, REGION_K))
            .collect::<Result<Vec<_>, _>>()?;
        let world_town = region(rom, &table, &mut cache, RegionId::Town, WORLD_K)?;
        let world_island = region(rom, &table, &mut cache, RegionId::Island, WORLD_K)?;
        let full = load_sea(rom)?;
        let sea = reduce_sea(&full, REGION_K);
        let world_sea = reduce_sea(&full, WORLD_K);
        let world = world_view(&world_town, &world_island);
        Ok(WorldMapArt {
            regions,
            world,
            sea,
            world_sea,
            world_town,
            world_island,
            files: table.iter().map(|e| e.file.clone()).collect(),
        })
    }

    pub fn region(&self, id: RegionId) -> &RegionMap {
        self.regions
            .iter()
            .find(|r| r.id == id)
            .expect("trois régions")
    }

    /// Ce qu'on sait de la vue du monde : `town` dit quelles cartes de la ville sont connues
    /// (dans l'ordre de ses `tiles`), `island` si l'île l'est. L'île inconnue : une limite
    /// ondulée en pointillés.
    pub fn world_layer(&self, town: &[bool], island: bool) -> Layer {
        let v = &self.world;
        let (w, h) = (v.w, v.h);
        let mut kind = vec![0u8; w * h];
        let mut land = vec![[0u8; 4]; w * h];
        let mut owner = vec![NONE; w * h];
        let mut put =
            |r: &RegionMap, (x0, y0): (usize, usize), shown: &dyn Fn(u8) -> bool, base: u8| {
                for y in 0..r.h {
                    for x in 0..r.w {
                        let (q, i) = ((y0 + y) * w + x0 + x, y * r.w + x);
                        if r.kind[i] == 0 {
                            continue;
                        }
                        owner[q] = r.owner[i].saturating_add(base);
                        if shown(r.owner[i]) {
                            (kind[q], land[q]) = (r.kind[i], r.land[i]);
                        } else {
                            kind[q] = 3;
                        }
                    }
                }
            };
        let known = |o: u8| town.get(usize::from(o)).copied().unwrap_or(true);
        put(&self.world_town, v.town_at, &known, 0);
        if island {
            put(&self.world_island, v.island_at, &|_| true, 100);
            // Une île : la mer pleine tout autour ; la route de la croisière, en mer.
            let around = distances(&kind, w, h, |k| k != 0, |k| k == 0);
            let right = v.island_at.0 + self.world_island.w + usize::from(ISLAND_RING);
            for (q, k) in kind.iter_mut().enumerate() {
                if *k == 0 && around[q] <= ISLAND_RING && q % w < right {
                    *k = 2;
                }
            }
            for &(px, py) in &v.route {
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let (x, y) = (px.round() as i32 + dx, py.round() as i32 + dy);
                        if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                            let q = y as usize * w + x as usize;
                            if kind[q] == 0 {
                                kind[q] = 2;
                            }
                        }
                    }
                }
            }
        } else {
            // L'île inconnue : l'ellipse, son bord en pointillés.
            for (q, k) in kind.iter_mut().enumerate() {
                if *k == 0 && unknown_shape(q % w, q / w, v.unknown) <= 1.0 {
                    *k = 3;
                    owner[q] = 200;
                }
            }
        }
        Layer::new(
            w,
            h,
            kind,
            land,
            owner,
            Some(WORLD_REACH),
            (0, 0),
            Some(UNKNOWN),
        )
    }
}

/// Ce qu'on sait d'une vue pour un état des découvertes (calculé une fois) : chaque gros pixel
/// dehors (0), terre (1), mer (2) ou lieu inconnu (3), le bord des lieux inconnus, la distance
/// du dehors à la mer. Une marge de `m` gros pixels l'entoure : la mer y continue de s'effacer
/// au lieu d'être coupée net au bord de la vue.
#[derive(Clone, Debug)]
pub struct Layer {
    pub w: usize,
    pub h: usize,
    /// La marge, et la taille avec elle (les tableaux qui suivent la couvrent).
    m: usize,
    pw: usize,
    ph: usize,
    kind: Vec<u8>,
    land: Vec<Rgba>,
    edge: Vec<bool>,
    dist: Vec<u16>,
    /// La distance de chaque gros pixel de carte au noir (le dehors hors de la mer) : le bord de la
    /// terre s'y efface par la même trame que la mer.
    rim: Vec<u16>,
    /// Jusqu'où la mer se prolonge hors des cartes (`None` : partout).
    reach: Option<u16>,
    /// Le gros pixel (0, 0), compté depuis l'origine du jeu (la mer s'y raccorde).
    sea_origin: (i32, i32),
    /// La couleur du dehors loin de la mer (`None` : transparent).
    outside: Option<Rgba>,
}

impl Layer {
    #[allow(clippy::too_many_arguments)]
    fn new(
        w: usize,
        h: usize,
        kind: Vec<u8>,
        land: Vec<Rgba>,
        owner: Vec<u8>,
        reach: Option<u16>,
        sea_origin: (i32, i32),
        outside: Option<Rgba>,
    ) -> Layer {
        // La marge : la portée de la mer, arrondie au multiple de 4 (la trame de Bayer garde son
        // motif).
        let m = usize::from(reach.unwrap_or(0)).div_ceil(4) * 4;
        let (pw, ph) = (w + 2 * m, h + 2 * m);
        let grow = |i: usize| (i / w + m) * pw + i % w + m;
        let mut pkind = vec![0u8; pw * ph];
        let mut pland = vec![[0u8; 4]; pw * ph];
        let mut powner = vec![NONE; pw * ph];
        for i in 0..w * h {
            (pkind[grow(i)], pland[grow(i)], powner[grow(i)]) = (kind[i], land[i], owner[i]);
        }
        let (kind, land, owner) = (pkind, pland, powner);
        let dist = distances(&kind, pw, ph, |k| k == 2, |k| k == 0);
        // Le noir : le dehors loin de la mer (la trame de la mer en est exclue) ; autour d'une île,
        // il n'y en a pas.
        let black: Vec<u8> = (0..pw * ph)
            .map(|i| {
                let sea = reach.is_none_or(|r| faded(dist[i], r, i % pw, i / pw));
                if kind[i] == 0 && !sea { 9 } else { kind[i] }
            })
            .collect();
        let rim = if reach.is_some() {
            // Au-delà du bord, c'est aussi le noir.
            let d = distances(&black, pw, ph, |k| k == 9, |k| k == 1 || k == 2);
            (d.iter().enumerate())
                .map(|(i, &d)| {
                    let (x, y) = (i % pw, i / pw);
                    let border = (x + 1).min(y + 1).min(pw - x).min(ph - y);
                    d.min(border.min(usize::from(u16::MAX)) as u16)
                })
                .collect()
        } else {
            vec![u16::MAX; pw * ph]
        };
        let edge = (0..pw * ph)
            .map(|i| {
                let (x, y) = (i % pw, i / pw);
                let same = |j: usize| kind[j] == 3 && owner[j] == owner[i];
                kind[i] == 3
                    && (x == 0
                        || y == 0
                        || x + 1 == pw
                        || y + 1 == ph
                        || !same(i - 1)
                        || !same(i + 1)
                        || !same(i - pw)
                        || !same(i + pw))
            })
            .collect();
        Layer {
            w,
            h,
            m,
            pw,
            ph,
            kind,
            land,
            edge,
            dist,
            rim,
            reach,
            sea_origin,
            outside,
        }
    }

    /// La marge autour de la vue, en gros pixels : à peindre aussi ([`Self::paint`]) pour que la
    /// mer s'efface jusqu'au bout.
    pub fn margin(&self) -> usize {
        self.m
    }

    /// L'indice du gros pixel `(x, y)` (compté depuis le coin de la vue), s'il est dans la marge.
    fn index(&self, x: i64, y: i64) -> Option<usize> {
        let (px, py) = (x + self.m as i64, y + self.m as i64);
        let inside = px >= 0 && py >= 0 && px < self.pw as i64 && py < self.ph as i64;
        inside.then(|| py as usize * self.pw + px as usize)
    }

    /// Le gros pixel `(x, y)` est-il vide (hors des cartes et de la mer) ? Là, un nom ne cache
    /// rien.
    pub fn blank(&self, x: i64, y: i64) -> bool {
        match self.index(x, y) {
            Some(i) => self.kind[i] == 0 && !self.sea_at(x, y),
            // Au-delà de la marge : le noir, sauf autour d'une île (la mer partout).
            None => self.reach.is_some(),
        }
    }

    /// Le gros pixel `(x, y)` (peut-être hors de la vue) est-il de la mer ?
    fn sea_at(&self, x: i64, y: i64) -> bool {
        let Some(i) = self.index(x, y) else {
            return self.reach.is_none();
        };
        let (px, py) = (i % self.pw, i / self.pw);
        match self.kind[i] {
            2 => true,
            0 => self.reach.is_none_or(|r| faded(self.dist[i], r, px, py)),
            _ => false,
        }
    }

    /// L'image (RGBA) de la vue agrandie de `pad` gros pixels de chaque côté (gauche, haut,
    /// droite, bas), image de mer `frame` : la terre, la mer, les lieux inconnus (l'intérieur
    /// sombre, le bord en pointillés qui avancent avec `frame`), le dehors. Rend l'image et sa
    /// taille.
    pub fn paint(
        &self,
        sea: &Sea,
        frame: usize,
        [l, t, r, b]: [usize; 4],
    ) -> (Vec<u8>, usize, usize) {
        let (w, h) = (self.w + l + r, self.h + t + b);
        let mut out = vec![0u8; w * h * 4];
        for (n, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((n % w) as i64 - l as i64, (n / w) as i64 - t as i64);
            let at = self.index(x, y);
            // Le bord de la terre qui touche le noir s'efface (la trame de la mer, sur RIM gros
            // pixels). La terre seulement : la mer s'efface déjà d'elle-même dans le noir (un
            // couloir de mer étroit, la route de la croisière, y deviendrait une traînée sombre).
            let rim = at.is_some_and(|i| {
                self.kind[i] == 1 && faded(self.rim[i], RIM, i % self.pw, i / self.pw)
            });
            *px = match at.map(|i| (i, self.kind[i])) {
                _ if rim => self.outside.unwrap_or([0; 4]),
                Some((i, 1)) => self.land[i],
                Some((i, 3)) => {
                    if self.edge[i] && (n % w + n / w + frame) % 8 < 4 {
                        DASH
                    } else {
                        HIDDEN
                    }
                }
                _ if self.sea_at(x, y) => sea.at(
                    frame,
                    self.sea_origin.0 + x as i32,
                    self.sea_origin.1 + y as i32,
                ),
                _ => self.outside.unwrap_or([0; 4]),
            };
        }
        (out, w, h)
    }
}

impl RegionMap {
    /// Ce qu'on sait de la région : `shown` dit quelles cartes sont connues (dans l'ordre de
    /// `tiles`) ; les autres, une limite en pointillés.
    pub fn layer(&self, shown: &[bool]) -> Layer {
        let known = |o: u8| shown.get(usize::from(o)).copied().unwrap_or(true);
        let kind: Vec<u8> = (self.kind.iter().zip(&self.owner))
            .map(|(&k, &o)| if k != 0 && !known(o) { 3 } else { k })
            .collect();
        let k = self.k as i32;
        Layer::new(
            self.w,
            self.h,
            kind,
            self.land.clone(),
            self.owner.clone(),
            self.id.reach(),
            (self.origin.0 / k, self.origin.1 / k),
            None,
        )
    }

    /// La boîte d'une carte, en gros pixels (`[x, y, largeur, hauteur]`).
    pub fn tile_box(&self, n: usize) -> [f32; 4] {
        let t = &self.tiles[n];
        let k = self.k as f32;
        [
            (t.at.0 + t.bounds[0] - self.origin.0) as f32 / k,
            (t.at.1 + t.bounds[1] - self.origin.1) as f32 / k,
            (t.bounds[2] - t.bounds[0]) as f32 / k,
            (t.bounds[3] - t.bounds[1]) as f32 / k,
        ]
    }
}

/// L'intérieur d'un lieu inconnu, et ses pointillés.
const HIDDEN: Rgba = [17, 29, 46, 255];
const DASH: Rgba = [200, 212, 232, 255];

/// La trame de Bayer 4 × 4 : un pixel à `d` de la mer, sur une portée `reach`, en est-il ?
fn faded(d: u16, reach: u16, x: usize, y: usize) -> bool {
    const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    if d >= reach {
        return false;
    }
    let t = 1.0 - f32::from(d) / f32::from(reach);
    t * 16.0 > f32::from(BAYER[(x & 3) + (y & 3) * 4]) + 0.5
}

/// L'inconnu : une ellipse au bord ondulé (±12 %) ; moins de 1 dedans.
pub fn unknown_shape(x: usize, y: usize, [cx, cy, rx, ry]: [f32; 4]) -> f32 {
    let (dx, dy) = ((x as f32 - cx) / rx, (y as f32 - cy) / ry);
    let a = dy.atan2(dx);
    dx.hypot(dy) / (1.0 + 0.07 * (a * 5.0).sin() + 0.05 * (a * 9.0 + 1.0).sin())
}

/// Les deux couches d'une carte rendues en RGBA (512 × 512), gardées d'une région à l'autre.
#[derive(Default)]
struct Pictures(Vec<(String, [Vec<Rgba>; 2])>);

impl Pictures {
    fn get(&mut self, rom: &Rom, picture: &str) -> Result<&[Vec<Rgba>; 2], AssetError> {
        if let Some(i) = self.0.iter().position(|(n, _)| n == picture) {
            return Ok(&self.0[i].1);
        }
        let file = |f: &str| plain_file(rom, &format!("smap/{picture}.lz/{f}"));
        let invalid = |f: &str| {
            let path = format!("smap/{picture}.lz/{f}");
            move |source| AssetError::Format { path, source }
        };
        let tiles = read_tiles(&file("char.NCGR")?).map_err(invalid("char.NCGR"))?;
        let palette = read_palette(&file("plt.NCLR")?).map_err(invalid("plt.NCLR"))?;
        let layer = |f: &str| -> Result<Vec<Rgba>, AssetError> {
            let screen = read_screen(&file(f)?).map_err(invalid(f))?;
            Ok(render_screen(&screen, &tiles, &palette)
                .map_err(invalid(f))?
                .pixels)
        };
        let layers = [layer("low.NSCR")?, layer("high.NSCR")?];
        self.0.push((picture.to_owned(), layers));
        Ok(&self.0.last().expect("posée").1)
    }
}

/// La carte de la table dont le fichier est `name`.
fn entry<'a>(table: &'a [MapEntry], name: &str) -> Result<&'a MapEntry, AssetError> {
    table
        .iter()
        .find(|e| e.file == name)
        .ok_or_else(|| AssetError::MissingFile(format!("carte {name}")))
}

/// Le nom de fichier de la carte que vise un passage.
fn target<'a>(table: &'a [MapEntry], warp: &crate::Warp) -> Option<&'a str> {
    (table.iter())
        .find(|e| e.name == warp.target)
        .map(|e| e.file.as_str())
}

/// Le centre d'un passage, en pixels de l'image de sa carte.
fn center(w: &crate::Warp) -> (i32, i32) {
    (w.x() * 8 + w.width() * 4, w.y() * 8 + w.height() * 4)
}

/// Les trois sentiers parallèles du Mont Kazama (`m_passage03` à `05`) : 416 pixels de large
/// chacun, mais seulement un couloir au milieu (x 192 à 224) sous une clairière de x 128 à 288 ;
/// leurs départs depuis `m_passage02` sont espacés de 160 pixels. Réduits à une bande de x 96 à
/// 320 (la clairière et 32 pixels d'arbres de chaque côté), ils se posent côte à côte : deux
/// voisins se recouvrent, et le sentier du milieu, posé en dernier ([`region`]), met ses arbres
/// entre sa clairière et celles des deux autres, comme dans le jeu (posées bord à bord, elles
/// feraient une seule plaine).
fn strip(name: &str, mut bounds: [i32; 4]) -> [i32; 4] {
    if matches!(name, "m_passage03" | "m_passage04" | "m_passage05") {
        (bounds[0], bounds[2]) = (96, 320);
    }
    bounds
}

/// La carte qu'un passage peut poser : `m_passage06` seulement depuis le sentier du milieu (ses
/// trois entrées sont espacées de 176 pixels, pas 160 : centrée, l'écart se partage).
fn placed_from(child: &str, parent: &str) -> bool {
    child != "m_passage06" || parent == "m_passage04"
}

/// Les cartes de la région posées l'une contre l'autre : chacune collée à sa voisine du côté
/// où son passage mène (bas, gauche, droite, haut : orientations 0 à 3), alignée sur le centre
/// des deux passages qui se répondent.
fn place(rom: &Rom, table: &[MapEntry], names: &[String]) -> Result<Vec<Placed>, AssetError> {
    let bounds = |name: &str| -> Result<[i32; 4], AssetError> {
        Ok(strip(
            name,
            load_map_grid(rom, entry(table, name)?.picture())?.camera_bounds(),
        ))
    };
    let mut placed = vec![Placed {
        name: names[0].clone(),
        at: (0, 0),
        bounds: bounds(&names[0])?,
    }];
    let mut next = 0;
    while next < placed.len() {
        let (a, (ax, ay), [x0, y0, x1, y1]) = {
            let p = &placed[next];
            (p.name.clone(), p.at, p.bounds)
        };
        next += 1;
        for warp in &entry(table, &a)?.warps {
            let Some(b) = target(table, warp) else {
                continue;
            };
            if !names.iter().any(|n| n == b)
                || placed.iter().any(|p| p.name == b)
                || !placed_from(b, &a)
            {
                continue;
            }
            let opposite = [3, 2, 1, 0][warp.facing().clamp(0, 3) as usize];
            let Some(back) = (entry(table, b)?.warps.iter())
                .find(|w| target(table, w) == Some(a.as_str()) && w.facing() == opposite)
            else {
                continue;
            };
            let bb = bounds(b)?;
            let ((px, py), (qx, qy)) = (center(warp), center(back));
            let at = match warp.facing() {
                2 => (ax + x1 - bb[0], ay + py - qy),
                1 => (ax + x0 - bb[2], ay + py - qy),
                3 => (ax + px - qx, ay + y0 - bb[3]),
                _ => (ax + px - qx, ay + y1 - bb[1]),
            };
            placed.push(Placed {
                name: b.to_owned(),
                at,
                bounds: bb,
            });
        }
    }
    if let Some(missing) = names.iter().find(|n| !placed.iter().any(|p| &p.name == *n)) {
        return Err(AssetError::MissingFile(format!(
            "carte du monde : {missing} sans passage vers sa région"
        )));
    }
    Ok(placed)
}

/// La couleur la plus fréquente d'un carré (la première rencontrée en cas d'égalité) ; `None`
/// pour un carré surtout transparent.
fn dominant(colors: impl Iterator<Item = Option<Rgba>>) -> Option<Rgba> {
    let mut counts: Vec<(Option<Rgba>, u32)> = Vec::with_capacity(36);
    for c in colors {
        match counts.iter_mut().find(|(k, _)| *k == c) {
            Some(entry) => entry.1 += 1,
            None => counts.push((c, 1)),
        }
    }
    let best = counts.iter().max_by_key(|(_, n)| *n).map(|(c, _)| *c);
    best.flatten()
}

/// Une région, réduite de `k`.
fn region(
    rom: &Rom,
    table: &[MapEntry],
    cache: &mut Pictures,
    id: RegionId,
    k: usize,
) -> Result<RegionMap, AssetError> {
    let names = id.maps();
    let tiles = place(rom, table, &names)?;
    let rx0 = tiles
        .iter()
        .map(|t| t.at.0 + t.bounds[0])
        .min()
        .unwrap_or(0);
    let ry0 = tiles
        .iter()
        .map(|t| t.at.1 + t.bounds[1])
        .min()
        .unwrap_or(0);
    let rx1 = tiles
        .iter()
        .map(|t| t.at.0 + t.bounds[2])
        .max()
        .unwrap_or(0);
    let ry1 = tiles
        .iter()
        .map(|t| t.at.1 + t.bounds[3])
        .max()
        .unwrap_or(0);
    let (fw, fh) = ((rx1 - rx0) as usize, (ry1 - ry0) as usize);
    // La région à 1 pour 1 : dans les bornes de chaque carte, ses deux couches (le fond, puis ce
    // qui passe devant) ; `inside` marque l'intérieur des bornes.
    let mut art: Vec<Option<Rgba>> = vec![None; fw * fh];
    let mut inside = vec![false; fw * fh];
    let mut own = vec![NONE; fw * fh];
    // Le sentier du milieu du Mont Kazama en dernier : ses arbres recouvrent les bords des deux
    // autres ([`strip`]).
    let mut order: Vec<usize> = (0..tiles.len()).collect();
    order.sort_by_key(|&n| tiles[n].name == "m_passage04");
    for n in order {
        let t = &tiles[n];
        let picture = entry(table, &t.name)?.picture().to_owned();
        let layers = cache.get(rom, &picture)?;
        let [x0, y0, x1, y1] = t.bounds;
        for y in y0..y1 {
            for x in x0..x1 {
                let (gx, gy) = (t.at.0 + x - rx0, t.at.1 + y - ry0);
                let i = gy as usize * fw + gx as usize;
                inside[i] = true;
                own[i] = n as u8;
                // Une carte posée par-dessus une autre la remplace entièrement.
                art[i] = None;
                for layer in layers {
                    let c = layer[(y * 512 + x) as usize];
                    if c[3] >= 128 {
                        art[i] = Some(c);
                    }
                }
            }
        }
    }
    // Chaque carré de k × k : dehors s'il est surtout hors des bornes, sinon terre (sa couleur
    // dominante) ou mer (surtout vide).
    let (w, h) = (fw / k, fh / k);
    let mut kind = vec![0u8; w * h];
    let mut land = vec![[0u8; 4]; w * h];
    let mut owner = vec![NONE; w * h];
    for y in 0..h {
        for x in 0..w {
            let cells = (0..k * k).map(|n| (y * k + n / k) * fw + x * k + n % k);
            if cells.clone().filter(|&i| inside[i]).count() * 2 < k * k {
                continue;
            }
            let q = y * w + x;
            owner[q] = own[(y * k + k / 2) * fw + x * k + k / 2];
            if owner[q] == NONE {
                owner[q] = cells
                    .clone()
                    .map(|i| own[i])
                    .find(|&o| o != NONE)
                    .unwrap_or(NONE);
            }
            match dominant(cells.filter(|&i| inside[i]).map(|i| art[i])) {
                Some(c) => (kind[q], land[q]) = (1, c),
                None => kind[q] = 2,
            }
        }
    }
    // Les portes vers d'autres lieux (une par destination) ; pas les sentiers parallèles.
    let mut places: Vec<Place> = Vec::new();
    for t in &tiles {
        for warp in &entry(table, &t.name)?.warps {
            let Some(to) = target(table, warp) else {
                continue;
            };
            let parallel = matches!(to, "m_passage03" | "m_passage05");
            if names.iter().any(|n| n == to) || parallel || places.iter().any(|p| p.to == to) {
                continue;
            }
            let (px, py) = center(warp);
            places.push(Place {
                to: to.to_owned(),
                from: t.name.clone(),
                x: (t.at.0 + px - rx0) as f32 / k as f32,
                y: (t.at.1 + py - ry0) as f32 / k as f32,
            });
        }
    }
    Ok(RegionMap {
        id,
        k,
        w,
        h,
        origin: (rx0, ry0),
        tiles,
        kind,
        land,
        owner,
        places,
    })
}

/// La distance (en pas de 4 voisins) de chaque case à la source la plus proche, en ne passant
/// que par les cases `open` ; `u16::MAX` : jamais atteinte.
fn distances(
    kind: &[u8],
    w: usize,
    h: usize,
    source: impl Fn(u8) -> bool,
    open: impl Fn(u8) -> bool,
) -> Vec<u16> {
    let mut dist = vec![u16::MAX; w * h];
    let mut queue = std::collections::VecDeque::new();
    for (i, &k) in kind.iter().enumerate() {
        if source(k) {
            dist[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % w, i / w);
        let next = dist[i].saturating_add(1);
        let around = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        for n in around.into_iter().flatten() {
            if open(kind[n]) && dist[n] > next {
                dist[n] = next;
                queue.push_back(n);
            }
        }
    }
    dist
}

/// La mer : 8 écrans de 256 × 256. Ses cases prennent la palette étendue n° 1, où le jeu recopie
/// la palette du moment (`AdvPalFadesInit`) ; la carte du monde prend celle du jour (la n° 0).
fn load_sea(rom: &Rom) -> Result<Vec<Vec<Rgba>>, AssetError> {
    let file = |f: &str| plain_file(rom, &format!("smap/sea.lz/{f}"));
    let invalid = |f: &str| {
        let path = format!("smap/sea.lz/{f}");
        move |source| AssetError::Format { path, source }
    };
    let tiles = read_tiles(&file("char.NCGR")?).map_err(invalid("char.NCGR"))?;
    let mut palette = read_palette(&file("plt.NCLR")?).map_err(invalid("plt.NCLR"))?;
    if palette.colors.len() >= 512 {
        let day: Vec<u16> = palette.colors[..256].to_vec();
        palette.colors[256..512].copy_from_slice(&day);
    }
    (0..8)
        .map(|n| {
            let name = format!("sea{n}.NSCR");
            let screen = read_screen(&file(&name)?).map_err(invalid(&name))?;
            Ok(render_screen(&screen, &tiles, &palette)
                .map_err(invalid(&name))?
                .pixels)
        })
        .collect()
}

/// La mer réduite de `k` (la couleur dominante de chaque carré).
fn reduce_sea(full: &[Vec<Rgba>], k: usize) -> Sea {
    let side = 256 / k;
    let frames = full
        .iter()
        .map(|frame| {
            (0..side * side)
                .map(|q| {
                    let (x, y) = (q % side, q / side);
                    let cells =
                        (0..k * k).map(|n| Some(frame[(y * k + n / k) * 256 + x * k + n % k]));
                    dominant(cells).unwrap_or([0, 0, 0, 255])
                })
                .collect()
        })
        .collect();
    Sea { k, side, frames }
}

/// La vue du monde : l'île à gauche (du côté de la mer de la Marina), la ville à droite, un écart
/// de 0,7 fois la largeur de l'île ; le tout dans une image de la proportion de la zone de la
/// carte à l'écran (`342 × 132` pixels DS : entre le titre et la bande de l'aide).
fn world_view(town: &RegionMap, island: &RegionMap) -> WorldView {
    let (m, gap) = (16, island.w * 7 / 10);
    let cw = island.w + gap + town.w + 2 * m;
    let ch = island.h.max(town.h) + 2 * m;
    let ratio = 342.0 / 132.0;
    let w = cw.max((ch as f32 * ratio).ceil() as usize);
    let h = ch.max((w as f32 / ratio).ceil() as usize);
    let (ox, oy) = ((w - cw) / 2, (h - ch) / 2);
    let island_at = (ox + m, oy + m + (ch - 2 * m - island.h) / 2);
    let town_at = (
        island_at.0 + island.w + gap,
        oy + m + (ch - 2 * m - town.h) / 2,
    );
    let k = WORLD_K as f32;
    let point = |r: &RegionMap, (x0, y0): (usize, usize), (name, lx, ly): (&str, i32, i32)| {
        let t = r
            .tiles
            .iter()
            .find(|t| t.name == name)
            .expect("carte de la région");
        (
            x0 as f32 + (t.at.0 + lx - r.origin.0) as f32 / k,
            y0 as f32 + (t.at.1 + ly - r.origin.1) as f32 / k,
        )
    };
    let (a, b) = (
        point(town, town_at, TOWN_DOCK),
        point(island, island_at, ISLAND_DOCK),
    );
    let mid = ((a.0 + b.0) / 2.0, (a.1.max(b.1) + 30.0).min(h as f32 - 4.0));
    let route: Vec<(f32, f32)> = (0..=200)
        .map(|i| {
            let s = i as f32 / 200.0;
            let u = 1.0 - s;
            (
                u * u * a.0 + 2.0 * u * s * mid.0 + s * s * b.0,
                u * u * a.1 + 2.0 * u * s * mid.1 + s * s * b.1,
            )
        })
        .collect();
    let t5 = town
        .tiles
        .iter()
        .find(|t| t.name == "all_map005")
        .expect("all_map005");
    let kazama = (
        town_at.0 as f32 + (t5.at.0 + (t5.bounds[0] + t5.bounds[2]) / 2 - town.origin.0) as f32 / k,
        town_at.1 as f32 + (t5.at.1 + t5.bounds[1] - town.origin.1) as f32 / k,
    );
    let (scx, scy) = (
        island_at.0 as f32 + island.w as f32 / 2.0,
        island_at.1 as f32 + island.h as f32 / 2.0,
    );
    let unknown = [
        scx,
        scy,
        (island.w as f32 * 0.72).min((scx - 2.0) / 1.12),
        (island.h as f32 * 0.6)
            .min((scy - 2.0) / 1.12)
            .min((h as f32 - scy - 2.0) / 1.12),
    ];
    WorldView {
        w,
        h,
        town_at,
        island_at,
        route,
        kazama,
        unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dominant_color_wins_and_mostly_empty_is_none() {
        let (r, g) = ([255, 0, 0, 255], [0, 255, 0, 255]);
        assert_eq!(dominant([Some(r), Some(g), Some(g)].into_iter()), Some(g));
        assert_eq!(dominant([None, None, Some(r)].into_iter()), None);
    }

    #[test]
    fn distances_go_around_closed_cells() {
        // 0 : ouvert ; 1 : fermé ; 2 : source. La case (2, 0) se rejoint par le bas.
        let kind = [2, 1, 0, 0, 0, 0];
        let d = distances(&kind, 3, 2, |k| k == 2, |k| k == 0);
        assert_eq!(d, [0, u16::MAX, 4, 1, 2, 3]);
    }
}
