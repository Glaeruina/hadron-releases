//! La carte du monde (Phase 13, amélioration PC ; maquettes `out/maquettes/monde/`, choix du
//! développeur du 2026-12-17).
//!
//! Image : sur la carte de l'histoire au large, Select déplie un plan. Il montre le monde (la
//! ville, le Mont Kazama, l'île au large) ou une région entière, centrée, d'un coup d'œil. Un
//! curseur (la croix, la manette, la souris) passe sur de petites icônes : le nom du lieu se
//! déplie. A sur une région du monde l'ouvre ; B revient au monde, puis ferme ; L et R passent
//! d'une vue à l'autre ; Select ferme. Le jeu attend pendant ce temps, comme sous l'écran des
//! rangs.
//!
//! Ce que le héros n'a pas encore vu reste caché sous des pointillés : les quartiers de Milcœur
//! jusqu'au jour où l'histoire l'y mène (sauf le sien), le Mont Kazama, l'île. Le plan ne s'ouvre
//! qu'une fois le premier Robo reçu (la fiche du bas en montre un). Rien de tout cela n'existe
//! sur la DS ([`hadron_assets::world_map`] : ce qui est calculé depuis la ROM).

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use hadron_assets::world_map::{Layer, RegionId, RegionMap, WorldMapArt};
use hadron_sim::adventure::keys::{A, B, DOWN, L, LEFT, R, RIGHT, UP, Y};

use crate::enhancements::Language;
use crate::hud_wide::{Canvas, Color, HudArt, Paint, text_width};

/// Select (le jeu ne le regarde pas sur la carte libre : le PC s'en sert).
pub const SELECT: u16 = 0x4;
/// L'image de la carte au large, en pixels DS.
const W: f32 = 342.0;
const H: f32 = 192.0;
/// La zone du plan : entre la plaque du titre et la bande de l'aide.
const AREA: [f32; 4] = [4.0, 22.0, 334.0, 146.0];
/// La zone du plan d'une vue : l'île, haute et étroite, prend toute la hauteur sous le titre
/// jusqu'à la bande de l'aide.
fn area(view: View) -> [f32; 4] {
    match view {
        View::Region(RegionId::Island) => [4.0, 21.0, 334.0, H - BAND - 23.0],
        _ => AREA,
    }
}

/// La bande de l'aide, en bas.
const BAND: f32 = 16.0;
/// Un pixel d'icône et un pixel du curseur, en pixels DS.
const ICON_U: f32 = 0.75;
const CURSOR_U: f32 = 0.8;
/// Le curseur avance de tant de pixels DS par image tenue.
const SPEED: f32 = 1.4;
/// Le curseur désigne une icône à moins de tant de pixels DS.
const REACH: f32 = 8.0;
/// Les tours pour que le nom se déplie (≈ 0,2 s).
const UNFOLD_TOURS: f32 = 6.0;

/// Ce que le plan montre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    World,
    Region(RegionId),
}

/// Ce que le héros connaît : les cartes de la ville (dans l'ordre de la région), la montagne,
/// l'île.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    town: Vec<bool>,
    kazama: bool,
    island: bool,
}

/// Ce que l'aventure dit au plan à chaque tour.
pub struct Context {
    /// Le plan peut s'ouvrir : la carte libre au large, le premier Robo reçu, aucun autre écran.
    pub allowed: bool,
    /// La carte reste montrée (sinon le plan se ferme).
    pub on_screen: bool,
    /// Le jour de l'histoire, la carte (n° de la table), le héros (pixels de la carte).
    pub day: u32,
    pub map: usize,
    pub player: (i32, i32),
    pub language: Language,
}

/// Les icônes du plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    House,
    Home,
    School,
    Nut,
    Bag,
    Robo,
    Badge,
    Dojo,
    Tree,
    Flask,
    Mountain,
    Bed,
    Tent,
    Trophy,
    Doc,
    Cave,
    City,
    Island,
    Unknown,
    Dot,
}

/// Une icône posée (pixels DS), son nom, la vue qu'A ouvre.
#[derive(Clone, Debug)]
pub struct Mark {
    pub x: f32,
    pub y: f32,
    pub icon: Icon,
    pub name: String,
    /// 0 : petite (les maisons), 1 : sur un badge, 2 : grande (l'île inconnue).
    pub size: u8,
    pub go: Option<View>,
}

/// Ce que le peintre dessine.
#[derive(Clone, Debug)]
pub struct WorldMapValues {
    pub image: Arc<Vec<u8>>,
    pub width: usize,
    pub dst: [f32; 4],
    pub title: String,
    pub help: String,
    /// L'aide de Y (cacher les symboles), en bas à gauche.
    pub help_left: String,
    pub note: Option<String>,
    /// Les noms écrits en grand (les quartiers, Milcœur et l'île dans le monde).
    pub labels: Vec<(String, f32, f32)>,
    /// Les « ? » des lieux inconnus.
    pub unknown: Vec<(f32, f32, f32)>,
    pub marks: Vec<Mark>,
    /// L'icône désignée et son dépliage (0 à 1).
    pub hover: Option<(usize, f32)>,
    pub cursor: (f32, f32),
    /// « Tu es ici » : la flèche rouge, et son rebond (0 à 1).
    pub here: Option<(f32, f32)>,
    pub bob: f32,
    /// La route de la croisière (pixels DS), son nom, l'avancée des carrés (0 à 1).
    pub route: Option<Vec<(f32, f32)>>,
    pub phase: f32,
}

/// La mise en page d'une vue : pixels DS par gros pixel, les noms des quartiers (milieu, haut).
#[derive(Clone, Debug)]
struct Layout {
    s: f32,
    labels: Vec<(String, f32, f32)>,
}

/// L'image peinte d'une vue : la vue, ce qui était connu, l'image de mer, l'image RGBA, sa
/// largeur, sa place (pixels DS).
type Painted = (View, Known, usize, Arc<Vec<u8>>, usize, [f32; 4]);

/// L'état du plan, gardé par l'aventure.
#[derive(Default)]
pub struct WorldScreen {
    art: Arc<OnceLock<Option<Arc<WorldMapArt>>>>,
    pub open: bool,
    view: Option<View>,
    /// Y : les symboles cachés (la carte seule).
    bare: bool,
    cursor: (f32, f32),
    hover: Option<usize>,
    since: u32,
    tours: u32,
    keys_before: u16,
    masked: u16,
    /// Les cartes où le héros est allé pendant cette séance (n° de la table).
    visited: BTreeSet<usize>,
    /// La dernière porte franchie depuis une région (la carte où elle mène).
    door: Option<String>,
    layer: Option<(View, Known, Arc<Layer>)>,
    /// La mise en page de la vue (l'échelle, les noms des quartiers placés), refaite avec la vue,
    /// les découvertes ou la langue.
    layout: Option<(View, Known, Language, Layout)>,
    image: Option<Painted>,
    /// La souris : sa dernière place vue, et les clics déjà pris.
    pointer_seen: Option<(f32, f32)>,
    mouse_led: bool,
    clicks_seen: u32,
    shown: Option<WorldMapValues>,
}

impl WorldScreen {
    /// Calcule la carte du monde sur un fil à part (≈ 0,4 s) : le plan ne s'ouvre qu'ensuite.
    pub fn load(&mut self, rom: Arc<hadron_rom::Rom>) {
        let slot = self.art.clone();
        std::thread::spawn(move || {
            let art = match WorldMapArt::load(&rom) {
                Ok(art) => Some(Arc::new(art)),
                Err(e) => {
                    eprintln!("carte du monde : {e}");
                    None
                }
            };
            let _ = slot.set(art);
        });
    }

    fn art(&self) -> Option<Arc<WorldMapArt>> {
        self.art.get().cloned().flatten()
    }

    /// Ce que le peintre dessine à ce tour (le plan ouvert).
    pub fn values(&self) -> Option<WorldMapValues> {
        self.shown.clone().filter(|_| self.open)
    }

    /// Un tour : note où va le héros ; Select ouvre ou ferme le plan ; ouvert, le plan prend
    /// toutes les touches (rendues au jeu une fois relâchées). Rend les touches pour le jeu.
    pub fn keys(
        &mut self,
        keys: u16,
        frames: u16,
        cx: &Context,
        pointer: Option<(f32, f32)>,
        clicks: u32,
    ) -> u16 {
        self.tours = self.tours.wrapping_add(1);
        let pressed = keys & !self.keys_before;
        self.keys_before = keys;
        let new_clicks = clicks.wrapping_sub(self.clicks_seen);
        self.clicks_seen = clicks;
        let Some(art) = self.art() else {
            return keys;
        };
        self.note(&art, cx);
        if self.open && (!cx.on_screen || pressed & SELECT != 0) {
            self.close(keys);
        } else if !self.open && cx.allowed && pressed & SELECT != 0 {
            self.open = true;
            self.masked |= keys;
            let view = self.view_of_hero(&art, cx);
            self.go(view);
        } else if self.open {
            self.steer(&art, cx, keys, pressed, frames, pointer, new_clicks);
        }
        if self.open {
            self.shown = Some(self.build(&art, cx));
            self.masked |= keys;
        }
        self.masked &= keys;
        if self.open { 0 } else { keys & !self.masked }
    }

    fn close(&mut self, keys: u16) {
        self.open = false;
        self.masked |= keys;
        self.shown = None;
    }

    fn go(&mut self, view: View) {
        self.view = Some(view);
        self.cursor = (AREA[0] + AREA[2] / 2.0, AREA[1] + AREA[3] / 2.0);
        self.hover = None;
    }

    /// Note la carte du héros : allée, et la porte par laquelle il est entré dans un intérieur.
    fn note(&mut self, art: &WorldMapArt, cx: &Context) {
        self.visited.insert(cx.map);
        let Some(file) = art.files.get(cx.map) else {
            return;
        };
        if RegionId::ALL
            .iter()
            .any(|&r| tile_of(art.region(r), file).is_some())
        {
            self.door = None;
        } else if (art.regions.iter()).any(|r| r.places.iter().any(|p| &p.to == file)) {
            self.door = Some(file.clone());
        }
    }

    /// La vue qui s'ouvre : la région où est le héros, sinon le monde.
    fn view_of_hero(&self, art: &WorldMapArt, cx: &Context) -> View {
        let file = art.files.get(cx.map).cloned().unwrap_or_default();
        let known = self.known(art, cx.day);
        for &r in &RegionId::ALL {
            let region = art.region(r);
            let inside = tile_of(region, &file).is_some()
                || self
                    .door
                    .as_ref()
                    .is_some_and(|d| region.places.iter().any(|p| &p.to == d));
            if inside && view_known(View::Region(r), &known) {
                return View::Region(r);
            }
        }
        View::World
    }

    /// Ce que le héros connaît, d'après l'histoire (le jour où elle l'y mène, lu dans ses textes)
    /// et ce qu'il a visité pendant la séance.
    fn known(&self, art: &WorldMapArt, day: u32) -> Known {
        let visited = |name: &str| {
            (self.visited.iter()).any(|&m| art.files.get(m).is_some_and(|f| f == name))
        };
        let town = art
            .region(RegionId::Town)
            .tiles
            .iter()
            .map(|t| {
                let by_story = match t.name.as_str() {
                    // Le Robo Club, « à Carillon » : jour 2 ; le labo du père, « à l'ouest de la
                    // Marina » : jour 3 ; le lycée Forestier, par Flancolline : jour 4 ; le
                    // sentier du Mont Kazama : jour 5.
                    "all_map003" => day >= 2,
                    "all_map001" | "all_map004" => day >= 3,
                    "all_map002" => day >= 4,
                    "all_map005" => day >= 5,
                    _ => true,
                };
                by_story || visited(&t.name)
            })
            .collect();
        let any = |r: RegionId| art.region(r).tiles.iter().any(|t| visited(&t.name));
        Known {
            town,
            kazama: day >= 5 || any(RegionId::Kazama),
            // L'arrivée de la croisière : le matin du jour 16.
            island: day >= 16 || any(RegionId::Island),
        }
    }

    /// Le plan ouvert : la croix et la souris déplacent le curseur ; A ouvre la vue de l'icône
    /// désignée ; B revient au monde, puis ferme ; L et R passent d'une vue connue à l'autre.
    #[allow(clippy::too_many_arguments)]
    fn steer(
        &mut self,
        art: &WorldMapArt,
        cx: &Context,
        keys: u16,
        pressed: u16,
        frames: u16,
        pointer: Option<(f32, f32)>,
        clicks: u32,
    ) {
        let view = self.view.unwrap_or(View::World);
        let known = self.known(art, cx.day);
        if pressed & B != 0 {
            match view {
                View::World => self.close(keys),
                View::Region(_) => self.go(View::World),
            }
            return;
        }
        if pressed & Y != 0 {
            self.bare = !self.bare;
        }
        if pressed & (L | R) != 0 {
            let views: Vec<View> = [View::World]
                .into_iter()
                .chain(RegionId::ALL.iter().map(|&r| View::Region(r)))
                .filter(|v| view_known(*v, &known))
                .collect();
            let at = views.iter().position(|v| *v == view).unwrap_or(0) as i32;
            let step = if pressed & R != 0 { 1 } else { -1 };
            let next = views[(at + step).rem_euclid(views.len() as i32) as usize];
            self.go(next);
            return;
        }
        // La souris mène dès qu'elle bouge ; la croix reprend la main dès qu'elle est tenue.
        if let Some(at) = pointer
            && pointer != self.pointer_seen
        {
            self.mouse_led = true;
            self.cursor = at;
        }
        self.pointer_seen = pointer;
        let dx = f32::from(i8::from(keys & RIGHT != 0) - i8::from(keys & LEFT != 0));
        let dy = f32::from(i8::from(keys & DOWN != 0) - i8::from(keys & UP != 0));
        let step = SPEED * f32::from(frames.max(1));
        if dx != 0.0 || dy != 0.0 {
            self.mouse_led = false;
            self.cursor.0 = (self.cursor.0 + dx * step).clamp(0.0, W - 1.0);
            self.cursor.1 = (self.cursor.1 + dy * step).clamp(0.0, H - 1.0);
        } else if !self.mouse_led
            && let Some(m) = self
                .hover
                .and_then(|i| self.shown.as_ref()?.marks.get(i).cloned())
        {
            // L'aimant de la croix : le curseur glisse vers l'icône désignée.
            self.cursor.0 += (m.x - self.cursor.0) * 0.35;
            self.cursor.1 += (m.y - self.cursor.1) * 0.35;
        }
        if pressed & A != 0 || clicks > 0 {
            let go = self
                .hover
                .and_then(|i| self.shown.as_ref()?.marks.get(i)?.go);
            if let Some(next) = go.filter(|v| view_known(*v, &known)) {
                self.go(next);
            }
        }
    }

    /// Ce que montre la vue en cours, pour ce tour.
    fn build(&mut self, art: &WorldMapArt, cx: &Context) -> WorldMapValues {
        let view = self.view.unwrap_or(View::World);
        let known = self.known(art, cx.day);
        let lang = cx.language;
        let frame = (self.tours / 5 % 8) as usize;
        // Ce qu'on sait de la vue, recalculé seulement quand cela change.
        if !matches!(&self.layer, Some((v, k, _)) if *v == view && *k == known) {
            let layer = match view {
                View::World => art.world_layer(&known.town, known.island),
                View::Region(RegionId::Town) => art.region(RegionId::Town).layer(&known.town),
                View::Region(r) => art.region(r).layer(&[]),
            };
            self.layer = Some((view, known.clone(), Arc::new(layer)));
            self.image = None;
        }
        let layer = self.layer.as_ref().expect("posée").2.clone();
        // La place de la vue : centrée dans la zone, aussi grande que possible tant que les noms
        // des quartiers trouvent leur place dans le noir ; une île : agrandie de mer jusqu'aux bords.
        if !matches!(&self.layout, Some((v, k, l, _)) if *v == view && *k == known && *l == lang) {
            let layout = layout(art, view, &known, lang, &layer);
            self.layout = Some((view, known.clone(), lang, layout));
            self.image = None;
        }
        let layout = self.layout.as_ref().expect("posée").3.clone();
        let s = layout.s;
        let zone = area(view);
        let mx = zone[0] + (zone[2] - layer.w as f32 * s) / 2.0;
        let my = zone[1] + (zone[3] - layer.h as f32 * s) / 2.0;
        let island = view == View::Region(RegionId::Island);
        let pad = if island {
            let c = |v: f32| (v / s).ceil().max(0.0) as usize;
            [
                c(mx),
                c(my),
                c(W - mx - layer.w as f32 * s),
                c(H - my - layer.h as f32 * s),
            ]
        } else {
            [layer.margin(); 4]
        };
        let sea = if view == View::World {
            &art.world_sea
        } else {
            &art.sea
        };
        if !matches!(&self.image, Some((v, k, f, ..)) if *v == view && *k == known && *f == frame) {
            let (rgba, w, h) = layer.paint(sea, frame, pad);
            let dst = [
                mx - pad[0] as f32 * s,
                my - pad[1] as f32 * s,
                w as f32 * s,
                h as f32 * s,
            ];
            self.image = Some((view, known.clone(), frame, Arc::new(rgba), w, dst));
        }
        let (_, _, _, image, width, dst) = self.image.clone().expect("peinte");
        let at = |x: f32, y: f32| (mx + x * s, my + y * s);
        let mut v = WorldMapValues {
            image,
            width,
            dst,
            title: String::new(),
            help: pick(lang, HELP).into(),
            help_left: pick(lang, HIDE).into(),
            note: None,
            labels: Vec::new(),
            unknown: Vec::new(),
            marks: Vec::new(),
            hover: None,
            cursor: self.cursor,
            here: None,
            bob: ((self.tours as f32 / 9.0).sin()).abs(),
            route: None,
            phase: (self.tours as f32 / 12.0) % 1.0,
        };
        let file = art.files.get(cx.map).cloned().unwrap_or_default();
        match view {
            View::World => self.world_marks(art, &known, lang, &file, at, &mut v),
            View::Region(r) => {
                let region = art.region(r);
                v.title = title(View::Region(r), lang).into();
                let shown =
                    |o: usize| r != RegionId::Town || known.town.get(o).copied().unwrap_or(true);
                for n in 0..region.tiles.len() {
                    let [bx, by, bw, bh] = region.tile_box(n);
                    if !shown(n) {
                        let (x, y) = at(bx + bw / 2.0, by + bh / 2.0);
                        v.unknown.push((x, y, (bw * s).min(bh * s)));
                    }
                }
                v.labels.extend(layout.labels.iter().cloned());
                for p in &region.places {
                    let from = region
                        .tiles
                        .iter()
                        .position(|t| t.name == p.from)
                        .unwrap_or(0);
                    if !shown(from) {
                        continue;
                    }
                    let (x, y) = at(p.x, p.y);
                    let go = match p.to.as_str() {
                        "m_passage01" if known.kazama => Some(View::Region(RegionId::Kazama)),
                        "all_map005" => Some(View::Region(RegionId::Town)),
                        _ => None,
                    };
                    let (icon, size) = icon_of(&p.to);
                    v.marks.push(Mark {
                        x,
                        y,
                        icon,
                        name: place_name(&p.to, lang).into(),
                        size,
                        go,
                    });
                }
                // « Tu es ici » : le héros sur une carte de la région, sinon la porte franchie.
                if let Some(n) = tile_of(region, &file) {
                    let t = &region.tiles[n];
                    let k = region.k as f32;
                    v.here = Some(at(
                        (t.at.0 + cx.player.0 - region.origin.0) as f32 / k,
                        (t.at.1 + cx.player.1 - region.origin.1) as f32 / k,
                    ));
                } else if let Some(d) = &self.door
                    && let Some(p) = region.places.iter().find(|p| &p.to == d)
                {
                    v.here = Some(at(p.x, p.y));
                }
            }
        }
        // L'icône sous le curseur : la plus proche, à moins de REACH pixels.
        let near = (v.marks.iter().enumerate())
            .map(|(i, m)| (i, (m.x - self.cursor.0).hypot(m.y - self.cursor.1)))
            .filter(|&(_, d)| d < REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        if near != self.hover {
            self.hover = near;
            self.since = self.tours;
        }
        v.hover = near.map(|i| {
            (
                i,
                ((self.tours - self.since) as f32 / UNFOLD_TOURS).min(1.0),
            )
        });
        if self.bare {
            v.marks.clear();
            v.labels.clear();
            v.unknown.clear();
            (v.here, v.route, v.hover) = (None, None, None);
        }
        v
    }

    /// Les icônes du monde : Milcœur, le Mont Kazama, l'île ; la route de la croisière.
    fn world_marks(
        &self,
        art: &WorldMapArt,
        known: &Known,
        lang: Language,
        file: &str,
        at: impl Fn(f32, f32) -> (f32, f32),
        v: &mut WorldMapValues,
    ) {
        let w = &art.world;
        v.title = title(View::World, lang).into();
        let (town, isle) = (&art.world_town, &art.world_island);
        let (tx, ty) = (w.town_at.0 as f32, w.town_at.1 as f32);
        let (ix, iy) = (w.island_at.0 as f32, w.island_at.1 as f32);
        let city = at(tx + town.w as f32 / 2.0, ty + town.h as f32 / 2.0);
        let name = |id| title(View::Region(id), lang);
        v.marks.push(Mark {
            x: city.0,
            y: city.1,
            icon: Icon::City,
            name: pretty(name(RegionId::Town)),
            size: 1,
            go: Some(View::Region(RegionId::Town)),
        });
        let (lx, ly) = at(tx + town.w as f32 / 2.0, ty + town.h as f32);
        v.labels.push((pretty(name(RegionId::Town)), lx, ly + 4.0));
        if known.kazama {
            let (kx, ky) = at(w.kazama.0, w.kazama.1);
            v.marks.push(Mark {
                x: kx,
                y: ky,
                icon: Icon::Mountain,
                name: pretty(name(RegionId::Kazama)),
                size: 1,
                go: Some(View::Region(RegionId::Kazama)),
            });
        }
        let center = at(ix + isle.w as f32 / 2.0, iy + isle.h as f32 / 2.0);
        if known.island {
            v.marks.push(Mark {
                x: center.0,
                y: center.1,
                icon: Icon::Island,
                name: pretty(name(RegionId::Island)),
                size: 1,
                go: Some(View::Region(RegionId::Island)),
            });
            let (lx, ly) = at(ix + isle.w as f32 / 2.0, iy + isle.h as f32);
            v.labels
                .push((pretty(name(RegionId::Island)), lx, ly + 4.0));
            let route = w.route.iter().map(|&(x, y)| at(x, y)).collect();
            v.route = Some(route);
            v.note = Some(pick(lang, NOT_TO_SCALE).into());
        } else {
            v.marks.push(Mark {
                x: center.0,
                y: center.1,
                icon: Icon::Unknown,
                name: "???".into(),
                size: 2,
                go: None,
            });
        }
        // « Tu es ici » : au-dessus de la région du héros.
        let region_of = |r: RegionId| {
            let region = art.region(r);
            tile_of(region, file).is_some()
                || self
                    .door
                    .as_ref()
                    .is_some_and(|d| region.places.iter().any(|p| &p.to == d))
        };
        let here = RegionId::ALL.iter().find(|&&r| region_of(r)).copied();
        v.here = here
            .and_then(|r| v.marks.iter().find(|m| m.go == Some(View::Region(r))))
            .map(|m| (m.x, m.y));
    }
}

/// La mise en page d'une vue : la plus grande échelle (en rapetissant par pas de 8 %) où le nom
/// de chaque quartier connu trouve une place dans le noir près de lui ([`place_labels`]) ; sinon,
/// la plus grande, les noms en haut de leur quartier.
fn layout(art: &WorldMapArt, view: View, known: &Known, lang: Language, layer: &Layer) -> Layout {
    let zone = area(view);
    let base = (zone[2] / layer.w as f32).min(zone[3] / layer.h as f32);
    let View::Region(RegionId::Town) = view else {
        return Layout {
            s: base,
            labels: Vec::new(),
        };
    };
    let region = art.region(RegionId::Town);
    let names: Vec<(usize, &str)> = (region.tiles.iter().enumerate())
        .filter(|(n, _)| known.town.get(*n).copied().unwrap_or(true))
        .filter_map(|(n, t)| Some((n, district(&t.name, lang)?)))
        .collect();
    let at = |s: f32| {
        let mx = AREA[0] + (AREA[2] - layer.w as f32 * s) / 2.0;
        let my = AREA[1] + (AREA[3] - layer.h as f32 * s) / 2.0;
        move |x: f32, y: f32| (mx + x * s, my + y * s)
    };
    // D'abord chaque nom au-dessus de son quartier (la carte rapetisse au besoin, jusqu'à 60 %) ;
    // sinon, n'importe quel côté.
    for above in [true, false] {
        for step in 0..8 {
            let s = base * (1.0 - 0.05 * step as f32);
            let items: Vec<(&str, [f32; 4])> = (names.iter())
                .map(|&(n, name)| {
                    let [bx, by, bw, bh] = region.tile_box(n);
                    let ((x0, y0), (x1, y1)) = (at(s)(bx, by), at(s)(bx + bw, by + bh));
                    (name, [x0, y0, x1, y1])
                })
                .collect();
            if let Some(labels) = place_labels(layer, &items, s, at(s), above) {
                return Layout { s, labels };
            }
        }
    }
    let labels = (names.iter())
        .map(|&(n, name)| {
            let [bx, by, bw, _] = region.tile_box(n);
            let (x, y) = at(base)(bx + bw / 2.0, by + 8.0);
            (name.to_owned(), x, y)
        })
        .collect();
    Layout { s: base, labels }
}

/// Le nom de chaque quartier (`items` : le nom, la boîte du quartier en pixels DS) dans le noir
/// près de lui : de toutes les places de la zone du plan (pas de 2 pixels), la plus proche du
/// quartier (au-dessus d'abord, à égalité ; seulement au-dessus et en face de lui si `above`) qui
/// ne cache ni carte ni mer, à 8 pixels au moins d'un autre nom. Rend le milieu et le haut de
/// chaque nom, ou `None` si l'un ne trouve pas de place.
fn place_labels(
    layer: &Layer,
    items: &[(&str, [f32; 4])],
    s: f32,
    at: impl Fn(f32, f32) -> (f32, f32),
    above: bool,
) -> Option<Vec<(String, f32, f32)>> {
    let (ox, oy) = at(0.0, 0.0);
    let blank = |[x0, y0, x1, y1]: [f32; 4]| {
        // Un point tous les deux gros pixels (au moins un par pixel DS).
        let step = (2.0 * s).min(1.0);
        let mut y = y0;
        while y <= y1 {
            let mut x = x0;
            while x <= x1 {
                let (gx, gy) = (((x - ox) / s).floor() as i64, ((y - oy) / s).floor() as i64);
                if !layer.blank(gx, gy) {
                    return false;
                }
                x += step;
            }
            y += step;
        }
        true
    };
    let mut placed: Vec<[f32; 4]> = Vec::new();
    let mut out = Vec::new();
    for &(name, [bx0, by0, bx1, by1]) in items {
        // La police du jeu : ≈ 6 pixels DS par lettre, 12 de haut.
        let (lw, lh) = (name.chars().count() as f32 * 6.0 + 2.0, 13.0);
        let mut spots = Vec::new();
        let mut y = AREA[1];
        while y + lh <= AREA[1] + AREA[3] {
            let mut x = AREA[0];
            while x + lw <= AREA[0] + AREA[2] {
                let dx = (bx0 - (x + lw)).max(x - bx1).max(0.0);
                let dy = (by0 - (y + lh)).max(y - by1).max(0.0);
                let over = y + lh <= by0;
                let d = dx.hypot(dy) + if over { 0.0 } else { 1.0 };
                let facing = x + lw > bx0 && x < bx1;
                if d <= 60.0 && (!above || (over && facing)) {
                    spots.push((d, x, y));
                }
                x += 2.0;
            }
            y += 2.0;
        }
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let free = |r: [f32; 4]| {
            placed.iter().all(|p| {
                r[2] + 8.0 < p[0] || p[2] + 8.0 < r[0] || r[3] + 8.0 < p[1] || p[3] + 8.0 < r[1]
            })
        };
        let (_, x, y) = spots.into_iter().find(|&(_, x, y)| {
            let r = [x, y, x + lw, y + lh];
            free(r) && blank(r)
        })?;
        placed.push([x, y, x + lw, y + lh]);
        out.push((name.to_owned(), x + lw / 2.0, y));
    }
    Some(out)
}

/// La vue est-elle connue (L, R et A n'ouvrent que celles-là) ?
fn view_known(v: View, known: &Known) -> bool {
    match v {
        View::World | View::Region(RegionId::Town) => true,
        View::Region(RegionId::Kazama) => known.kazama,
        View::Region(RegionId::Island) => known.island,
    }
}

/// Le n° de la carte `file` dans la région.
fn tile_of(region: &RegionMap, file: &str) -> Option<usize> {
    region.tiles.iter().position(|t| t.name == file)
}

/// « MILCŒUR » → « Milcœur » (les noms écrits en grand sous les régions du monde).
fn pretty(s: &str) -> String {
    let mut out = String::new();
    for (i, word) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let lower = word.to_lowercase();
        let mut chars = lower.chars();
        if let Some(c) = chars.next() {
            out.extend(c.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

// Les noms, dans l'ordre anglais, français, allemand, espagnol, italien : ceux du jeu, tirés de
// ses textes (l'anglais de la ROM USA, les quatre autres de la ROM Europe : `out/monde/alllang.py`).
// Le jeu ne nomme la ville qu'en français (Milcœur) ; ailleurs, le titre prend le nom du lycée
// (Midheart High, Mittherz-Schule, Instituto Megutaki, Istituto Meridiana), qui est aussi celui
// du panneau de la carte. Les mots que le jeu n'écrit jamais (l'aide, la croisière, « Lieu »,
// « Maison », la boutique de dioramas, la caverne en allemand, en espagnol et en italien) sont
// les nôtres.

/// Le mot de la langue `lang` (l'anglais pour une langue inconnue).
fn pick(lang: Language, words: [&'static str; 5]) -> &'static str {
    match lang {
        Language::English => words[0],
        Language::French => words[1],
        Language::German => words[2],
        Language::Spanish => words[3],
        Language::Italian => words[4],
    }
}

const HELP: [&str; 5] = [
    "A: open   B: back   L R: region   SELECT: close",
    "A : voir   B : retour   L R : région   SELECT : fermer",
    "A: öffnen   B: zurück   L R: Region   SELECT: schließen",
    "A: abrir   B: volver   L R: región   SELECT: cerrar",
    "A: apri   B: indietro   L R: regione   SELECT: chiudi",
];
const HIDE: [&str; 5] = [
    "Y: icons",
    "Y : symboles",
    "Y: Symbole",
    "Y: símbolos",
    "Y: simboli",
];
const NOT_TO_SCALE: [&str; 5] = [
    "Distance not to scale",
    "Distance non à l'échelle",
    "Entfernung nicht maßstabsgetreu",
    "Distancia no a escala",
    "Distanza non in scala",
];

fn title(v: View, lang: Language) -> &'static str {
    pick(
        lang,
        match v {
            View::World => ["THE WORLD", "LE MONDE", "DIE WELT", "EL MUNDO", "IL MONDO"],
            View::Region(RegionId::Town) => {
                ["MIDHEART", "MILCŒUR", "MITTHERZ", "MEGUTAKI", "MERIDIANA"]
            }
            View::Region(RegionId::Island) => [
                "ENCEPHALON ISLE",
                "ÎLE ENCÉPHALON",
                "INSEL NEURONIA",
                "ISLA ENCEPHALON",
                "ISOLA ENCEFALO",
            ],
            View::Region(RegionId::Kazama) => [
                "MT. ZEPHYR",
                "MONT KAZAMA",
                "BERG ZEPHYR",
                "PIKOCHIKO",
                "MT. ZEFIRO",
            ],
        },
    )
}

fn district(map: &str, lang: Language) -> Option<&'static str> {
    let words = match map {
        "all_map001" => [
            "Harbor District",
            "Marina",
            "Hafenviertel",
            "Distrito del Puerto",
            "Quartiere del Porto",
        ],
        "all_map002" => [
            "Hillside",
            "Flancolline",
            "Villenviertel",
            "Rikosaki",
            "Poggiovilla",
        ],
        "all_map003" => [
            "Central District",
            "Carillon",
            "Stadtzentrum",
            "Distrito Central",
            "Centro città",
        ],
        _ => return None,
    };
    Some(pick(lang, words))
}

fn place_name(to: &str, lang: Language) -> &'static str {
    let words = match to {
        "player_house" => [
            "Your house",
            "Ta maison",
            "Dein Haus",
            "Tu casa",
            "Casa tua",
        ],
        // Les maisons des amis (la petite icône des maisons, seul le nom change) : Liv, Dennis,
        // Serene, Tanya (Nina, Théo, Dolly, Natacha en français).
        "saki_house" => [
            "Liv's house",
            "Chez Nina",
            "Julias Haus",
            "Casa de Saki",
            "Casa di Livia",
        ],
        "tohru_house" => [
            "Dennis' house",
            "Chez Théo",
            "Jans Haus",
            "Casa de Toru",
            "Casa di Dennis",
        ],
        "hina_house" => [
            "Serene's house",
            "Chez Dolly",
            "Saskias Haus",
            "Casa de Hitomi",
            "Casa di Selene",
        ],
        // La maison rose de la Marina, où vit la mère de Tanya.
        "tomo_house" => [
            "Tanya's house",
            "Chez Natacha",
            "Tanjas Haus",
            "Casa de Tomoka",
            "Casa di Gemma",
        ],
        "sc_A_ground00" => [
            "Midheart High",
            "Lycée de Milcœur",
            "Mittherz-Schule",
            "Instituto Megutaki",
            "Istituto Meridiana",
        ],
        "sc_B_ground" => [
            "Forester Prep",
            "Lycée Forestier",
            "Waldmann-Schule",
            "Academia Mukaro",
            "Liceo Foltaselva",
        ],
        "sc_C_ground00" => [
            "Bayside Academy",
            "Lycée Beauport",
            "Wasserbrook-Schule",
            "Instituto Katetoru",
            "Accademia Ammiraglia",
        ],
        "sta_lobby" => [
            "Robocenter",
            "Robo Club",
            "Robocenter",
            "Robocenter",
            "Centro Robo",
        ],
        "police_ent" => [
            "Police",
            "Police",
            "Polizei",
            "Central DCR",
            "Stazione di polizia",
        ],
        "police_dojo" => ["Dojo", "Dojo", "Dojo", "Dojo", "Dojo"],
        "parts_shop" | "parts_shop_B" => [
            "Parts shop",
            "Boutique Robo",
            "Roboshop",
            "Tienda de piezas",
            "Negozio di pezzi",
        ],
        "goods_shop" | "goods_shop_B" => [
            "Diorama shop",
            "Magasin de dioramas",
            "Diorama-Laden",
            "Tienda de dioramas",
            "Negozio di diorami",
        ],
        // Le jeu ne nomme pas ses deux parcs ; les fichiers : `park_S` (petit), `park_L` (grand).
        "park_S" => [
            "Small Park",
            "Petit parc",
            "Kleiner Park",
            "Parque pequeño",
            "Parco piccolo",
        ],
        "park_L" => [
            "Large Park",
            "Grand parc",
            "Großer Park",
            "Parque grande",
            "Parco grande",
        ],
        "neo_1f" => ["NeoBrain", "NéoBrain", "NeoBrain", "NeoRobo", "NeoBrain"],
        "m_passage01" => [
            "Mt. Zephyr",
            "Mont Kazama",
            "Berg Zephyr",
            "Pikochiko",
            "Mt. Zefiro",
        ],
        // Le sage du Mont Kazama : Stark, Tatsuya, Severin, Musou, Musu.
        "m_room_A" => [
            "Stark's place",
            "Chez Tatsuya",
            "Bei Severin",
            "Casa de Musou",
            "Casa di Musu",
        ],
        "all_map005" => [
            "To Hillside",
            "Vers Flancolline",
            "Zum Villenviertel",
            "Hacia Rikosaki",
            "Verso Poggiovilla",
        ],
        "hotel_hall" => ["Hotel", "Hôtel", "Hotel", "Pabellón", "Albergo"],
        "labo_1F_lobby" => ["Lab", "Labo", "Labor", "Laboratorio", "Laboratorio"],
        "fuka_ten" => ["Tent", "Tente", "Zelt", "Tienda de campaña", "Tenda"],
        "tournament_office" => [
            "Admin hall",
            "Administration",
            "Turniervorhalle",
            "Administración",
            "Sala amministrativa",
        ],
        "GRC_arena" => [
            "Robo Cup",
            "Coupe Robo",
            "Robocup",
            "Copa Custom Robo",
            "Robo Cup",
        ],
        t if t.contains("house") => ["House", "Maison", "Haus", "Casa", "Casa"],
        _ => ["Place", "Lieu", "Ort", "Lugar", "Luogo"],
    };
    pick(lang, words)
}

fn icon_of(to: &str) -> (Icon, u8) {
    let icon = match to {
        "player_house" => Icon::Home,
        "sc_A_ground00" | "sc_B_ground" | "sc_C_ground00" => Icon::School,
        "sta_lobby" => Icon::Robo,
        "police_ent" => Icon::Badge,
        "police_dojo" => Icon::Dojo,
        "parts_shop" | "parts_shop_B" => Icon::Nut,
        "goods_shop" | "goods_shop_B" => Icon::Bag,
        "park_L" | "park_S" => Icon::Tree,
        "neo_1f" | "labo_1F_lobby" => Icon::Flask,
        "m_passage01" | "all_map005" => Icon::Mountain,
        "m_room_A" => Icon::House,
        "hotel_hall" => Icon::Bed,
        "fuka_ten" => Icon::Tent,
        "tournament_office" => Icon::Doc,
        "GRC_arena" => Icon::Trophy,
        t if t.contains("house") => return (Icon::House, 0),
        _ => return (Icon::Dot, 0),
    };
    (icon, 1)
}

/// Les icônes : 9 × 9 pixels ; `.` transparent, sinon une lettre de [`color`].
fn bitmap(icon: Icon) -> &'static [&'static str] {
    match icon {
        Icon::House => &[
            "....k....",
            "...krk...",
            "..krrrk..",
            ".krrrrrk.",
            "kkkkkkkkk",
            ".kwwwwwk.",
            ".kwnnwbk.",
            ".kwnnwwk.",
            ".kkkkkkk.",
        ],
        Icon::Home => &[
            "....k....",
            "...kyk...",
            "..kyyyk..",
            ".kyyyyyk.",
            "kkkkkkkkk",
            ".kwwwwwk.",
            ".kwnnwrk.",
            ".kwnnwwk.",
            ".kkkkkkk.",
        ],
        Icon::School => &[
            "..kyyk...",
            "..kyk....",
            "..kk.....",
            ".kkkkkkk.",
            "kbwbwbwbk",
            "kwwwwwwwk",
            "kbwbnbwbk",
            "kwwwnwwwk",
            "kkkkkkkkk",
        ],
        Icon::Nut => &[
            "...kkk...",
            "..ksssk..",
            ".ksssssk.",
            "ksssksssk",
            "kssk.kssk",
            "ksssksssk",
            ".ksssssk.",
            "..ksssk..",
            "...kkk...",
        ],
        Icon::Bag => &[
            "...kkk...",
            "..k...k..",
            ".kkkkkkk.",
            ".kyyyyyk.",
            ".kyyyyyk.",
            ".kyywyyk.",
            ".kyyyyyk.",
            ".kyyyyyk.",
            ".kkkkkkk.",
        ],
        Icon::Robo => &[
            "....k....",
            "....r....",
            ".kkkkkkk.",
            ".ksssssk.",
            ".ksbsbsk.",
            ".ksssssk.",
            ".kskkksk.",
            ".ksssssk.",
            ".kkkkkkk.",
        ],
        Icon::Badge => &[
            "....k....",
            "...kyk...",
            "kkkyyykkk",
            "kyyyyyyyk",
            ".kyyyyyk.",
            "..kyyyk..",
            ".kyykyyk.",
            ".kyk.kyk.",
            ".kk...kk.",
        ],
        Icon::Dojo => &[
            "k........",
            "kkkkkkkk.",
            "kwwwwwwk.",
            "kwwrrwwk.",
            "kwwrrwwk.",
            "kwwwwwwk.",
            "kkkkkkkk.",
            "k........",
            "k........",
        ],
        Icon::Tree => &[
            "...kkk...",
            "..kgggk..",
            ".kgggggk.",
            "kgggggggk",
            ".kgggggk.",
            "..kknkk..",
            "...knk...",
            "...knk...",
            "..kkkkk..",
        ],
        // Choisie par le développeur (2026-12-17) parmi les maquettes `out/maquettes/monde/
        // icones.html` : le motif B en pixels (16 × 16), comme Milcœur.
        Icon::Flask => &[
            "......kkkk......",
            ".....kkkkkk.....",
            ".....kkddkk.....",
            ".....kkddkk.....",
            ".....kkddkk.....",
            ".....kkddkk.....",
            ".....kksskk.....",
            "....kkdwwdkk....",
            "....kkwwwwkk....",
            "...kkdwwwwdkk...",
            "...kdbbbbbbdk...",
            "..kkbbbbbbbbkk..",
            "..kbbbbbbbbbbk..",
            ".kkbbbbbbbbbbk..",
            "..kkkkkkkkkkk...",
            "....kkkkkkkk....",
        ],
        Icon::Mountain => &[
            ".........",
            "....k....",
            "...kwk...",
            "..kwwwk..",
            "..knwnk..",
            ".knnnnnk.",
            ".knnnnnk.",
            "kgnnnnngk",
            "kkkkkkkkk",
        ],
        Icon::Bed => &[
            ".........",
            "k........",
            "kwwk.....",
            "kwwkkkkkk",
            "krrrrrrrk",
            "krrrrrrrk",
            "kkkkkkkkk",
            "k.......k",
            ".........",
        ],
        Icon::Tent => &[
            "....k....",
            "...krk...",
            "..krrrk..",
            "..krwrk..",
            ".krrwrrk.",
            ".krwwwrk.",
            "krrwwwrrk",
            "kkkkkkkkk",
            ".........",
        ],
        Icon::Trophy => &[
            ".kkkkkkk.",
            "kkyyyyykk",
            "kykyyykyk",
            ".kyyyyyk.",
            "..kyyyk..",
            "...kyk...",
            "...kyk...",
            "..kyyyk..",
            "..kkkkk..",
        ],
        Icon::Doc => &[
            ".kkkkkk..",
            ".kwwwwkk.",
            ".kwkkwwk.",
            ".kwwwwwk.",
            ".kwkkkwk.",
            ".kwwwwwk.",
            ".kwkkkwk.",
            ".kwwwwwk.",
            ".kkkkkkk.",
        ],
        Icon::Cave => &[
            ".........",
            "...kkk...",
            "..knnnk..",
            ".knnnnnk.",
            ".knkkknk.",
            "knk...knk",
            "knk...knk",
            "kkk...kkk",
            ".........",
        ],
        Icon::City => &[
            "................",
            "................",
            ".....kkkkk......",
            "....kkkkkkk.....",
            "....kkwwskkkkk..",
            "....kkwbskkkkkk.",
            ".kkkkkwwskdddkkk",
            "kkkkkkwbsksssdkk",
            "kkdsdkwwsksssdkk",
            "kkdsdkwbsksssdkk",
            "kkdsdkwwsksssdkk",
            "kkdsdkwwsksssdkk",
            "kkdsdkwwsksssdkk",
            "kkkddkdddkdddkkk",
            ".kkkkkkkkkkkkkk.",
            "..kkkkkkkkkkkk..",
        ],
        Icon::Island => &[
            "..kkk.kk.",
            ".kgggkggk",
            "kggkgnkgk",
            ".kk.kn.k.",
            "....kn...",
            "...kn....",
            ".kkknkkk.",
            "kyyyyyyyk",
            "bkkkkkkkb",
        ],
        Icon::Unknown => &[
            ".kkkkkk..",
            "kyyyyyyk.",
            "kykkkkyyk",
            "kkk..kyyk",
            "....kyyk.",
            "...kyyk..",
            "...kkkk..",
            "...kyyk..",
            "...kkkk..",
        ],
        Icon::Dot => &[
            ".........",
            ".........",
            "...kkk...",
            "..kyyyk..",
            "..kyyyk..",
            "..kyyyk..",
            "...kkk...",
            ".........",
            ".........",
        ],
    }
}

/// Le curseur : la flèche des listes du jeu (`scenario/cursor6.lz` : vert clair en haut, vert
/// foncé en bas, bord noir), tournée en pointeur, la pointe en haut à gauche.
const CURSOR: [&str; 12] = [
    "k.........",
    "kk........",
    "kGk.......",
    "kGGk......",
    "kGGGk.....",
    "kGGGGk....",
    "kGGGGGk...",
    "kGGGGGGk..",
    "kGGDDDDDk.",
    "kGDDDkkkk.",
    "kDDkk.....",
    "kkk.......",
];

const fn rgb(c: u32) -> Color {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        1.0,
    ]
}

fn color(c: u8) -> Color {
    rgb(match c {
        b'k' => 0x1a1410,
        b'w' => 0xf4f4f0,
        b'r' => 0xd83a30,
        b'y' => 0xf2c230,
        b'g' => 0x3fa046,
        b'b' => 0x3a78d8,
        b'n' => 0x8a5a32,
        b's' => 0xa8b2be,
        b'G' => 0x00ff7b,
        b'D' => 0x00a529,
        _ => 0x5a6470,
    })
}

const BG: Color = rgb(0x0d1622);
const PLATE: Color = rgb(0x203a6e);
const BORDER: Color = rgb(0xe8eef8);
const GOLD: Color = rgb(0xffe9a0);
const INK: Color = rgb(0xffffff);
const EDGE: Color = rgb(0x0b1020);
const SHADOW: Color = [0.0, 0.0, 0.0, 0.45];

/// Peint le plan sur la feuille du HUD de la carte.
pub(crate) fn paint(cv: &mut Canvas, hud: &HudArt, v: &WorldMapValues) {
    let font = &hud.font;
    cv.rect(0.0, 0.0, W, H, &Paint::Solid(BG));
    let h = v.image.len() / 4 / v.width.max(1);
    cv.image(&v.image, v.width, [0, 0, v.width as u32, h as u32], v.dst);
    // Les noms en grand, les « ? » des lieux inconnus.
    for (s, x, y) in &v.labels {
        let w = text_width(font, s);
        cv.text(
            font,
            s,
            (x - w / 2.0).round(),
            y.round(),
            GOLD,
            Some(rgb(0x3a2400)),
        );
    }
    for &(x, y, size) in &v.unknown {
        let k = (size / 40.0).clamp(1.0, 3.0).floor();
        let w = text_width(font, "?") * k;
        cv.text_scaled(
            font,
            "?",
            ((x - w / 2.0).round(), (y - 6.0 * k).round(), k),
            GOLD,
            Some(rgb(0x3a2400)),
        );
    }
    // La route de la croisière : des carrés qui avancent.
    // La route de la croisière : des points qui avancent, le paquebot au milieu (les points
    // s'écartent de lui), qui se balance doucement.
    if let Some(route) = &v.route {
        let len: f32 = route
            .windows(2)
            .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1))
            .sum();
        let boat = point_along(route, len / 2.0);
        let n = (len / 4.5) as usize;
        for i in 0..n {
            let target = (i as f32 + v.phase) / n as f32 * len;
            let p = point_along(route, target);
            if (p.0 - boat.0).hypot(p.1 - boat.1) < 9.0 {
                continue;
            }
            cv.rect(p.0 - 1.0, p.1 - 1.0, 2.0, 2.0, &Paint::Solid(INK));
        }
        ship(cv, (boat.0, boat.1 - (v.bob * 1.5).round() * 0.5));
    }
    // Les icônes ; celle du curseur, levée, au bord doré.
    for (i, m) in v.marks.iter().enumerate() {
        let on = v.hover.is_some_and(|(h, _)| h == i);
        let u = match m.size {
            0 => ICON_U * 0.6,
            2 => ICON_U * 2.0,
            _ => ICON_U,
        };
        icon(
            cv,
            m.icon,
            (m.x, m.y - if on { 2.0 * u } else { 0.0 }),
            u,
            m.size == 1,
            on,
        );
    }
    if let Some((x, y)) = v.here {
        let top = y - 7.0 - (v.bob * 3.0).round();
        let tri = [(x, top), (x - 4.0, top - 5.0), (x + 4.0, top - 5.0)];
        cv.fill(&tri, &Paint::Solid(rgb(0xff4040)));
        cv.stroke(
            &[
                (x, top),
                (x - 4.0, top - 5.0),
                (x + 4.0, top - 5.0),
                (x, top),
            ],
            0.75,
            EDGE,
        );
    }
    // Le nom qui se déplie depuis l'icône désignée.
    if let Some((i, open)) = v.hover
        && let Some(m) = v.marks.get(i)
    {
        let k = 0.75;
        let e = 1.0 - (1.0 - open).powi(3);
        let full = text_width(font, &m.name) * k + 8.0;
        let w = (full * e).max(3.0);
        let right = m.x + 10.0 + full < W - 4.0;
        let (x, y) = (if right { m.x + 9.0 } else { m.x - 9.0 - w }, m.y - 6.0);
        plate(cv, [x, y, w, 12.0]);
        // Les lettres paraissent à mesure que la plaque s'ouvre.
        let shown: String = m
            .name
            .chars()
            .take(((m.name.chars().count() as f32) * e).ceil() as usize)
            .collect();
        let tx = if right { x + 4.0 } else { x + w - full + 4.0 };
        if open >= 1.0 || right {
            cv.text_scaled(font, &shown, (tx.round(), (y + 2.0).round(), k), INK, None);
        }
    }
    // La plaque du titre, la bande de l'aide, la note.
    let tw = text_width(font, &v.title);
    plate(cv, [6.0, 3.0, tw + 10.0, 15.0]);
    cv.text(font, &v.title, 11.0, 5.0, INK, None);
    cv.rect(
        0.0,
        H - BAND,
        W,
        BAND,
        &Paint::Solid([0.03, 0.055, 0.094, 0.9]),
    );
    cv.rect(0.0, H - BAND, W, 0.75, &Paint::Solid(BORDER));
    let k = 0.75;
    let hw = text_width(font, &v.help) * k;
    cv.text_scaled(
        font,
        &v.help,
        ((W - 6.0 - hw).round(), H - BAND + 4.0, k),
        INK,
        None,
    );
    cv.text_scaled(font, &v.help_left, (6.0, H - BAND + 4.0, k), INK, None);
    if let Some(note) = &v.note {
        let nw = text_width(font, note) * k;
        let at = ((W - 6.0 - nw).round(), 7.0, k);
        cv.text_scaled(font, note, at, rgb(0xb9c8e6), Some(EDGE));
    }
    // Le curseur, au-dessus de tout.
    let (cx, cy) = v.cursor;
    for (y, row) in CURSOR.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if c != b'.' {
                let (px, py) = (cx + x as f32 * CURSOR_U, cy + y as f32 * CURSOR_U);
                cv.rect(px, py, CURSOR_U, CURSOR_U, &Paint::Solid(color(c)));
            }
        }
    }
}

/// Le paquebot de la croisière (12 × 7 pixels d'un pixel DS), centré sur `(x, y)` : coque
/// blanche, liseré rouge, cheminée ; un bord bleu nuit à demi transparent plutôt qu'un trait noir,
/// pour qu'il se fonde dans la mer comme le reste du plan.
fn ship(cv: &mut Canvas, (x, y): (f32, f32)) {
    const SHIP: [&str; 7] = [
        ".....rr.....",
        ".....ss.....",
        "...wwwwww...",
        "..wbwbwbww..",
        "wwwwwwwwwwww",
        ".rrrrrrrrrr.",
        "..bbbbbbbb..",
    ];
    let u = 1.0;
    let (x0, y0) = (x - 6.0 * u, y - 3.5 * u);
    let lit = |i: i32, j: i32| {
        (0..7).contains(&j)
            && (0..12).contains(&i)
            && SHIP[j as usize].as_bytes()[i as usize] != b'.'
    };
    let soft = Paint::Solid([0.04, 0.08, 0.16, 0.45]);
    for j in -1..8 {
        for i in -1..13 {
            let near = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(di, dj)| lit(i + di, j + dj));
            if !lit(i, j) && near {
                cv.rect(x0 + i as f32 * u, y0 + j as f32 * u, u, u, &soft);
            }
        }
    }
    for (j, row) in SHIP.iter().enumerate() {
        for (i, c) in row.bytes().enumerate() {
            if c != b'.' {
                cv.rect(
                    x0 + i as f32 * u,
                    y0 + j as f32 * u,
                    u,
                    u,
                    &Paint::Solid(color(c)),
                );
            }
        }
    }
}

/// Une plaque : le bleu nuit des menus, un bord clair.
fn plate(cv: &mut Canvas, [x, y, w, h]: [f32; 4]) {
    cv.rect(x, y, w, h, &Paint::Solid(PLATE));
    let b = Paint::Solid(BORDER);
    cv.rect(x, y, w, 0.75, &b);
    cv.rect(x, y + h - 0.75, w, 0.75, &b);
    cv.rect(x, y, 0.75, h, &b);
    cv.rect(x + w - 0.75, y, 0.75, h, &b);
}

/// Une icône de 9 × 9 pixels de `u` pixels DS (ou de 16 × 16, ses pixels plus fins pour la même
/// place), centrée sur `(x, y)` ; sur un badge (13 × 13 pixels de `u`, coins coupés, ombre) si
/// `badge` ; le bord du badge doré sous le curseur.
fn icon(cv: &mut Canvas, which: Icon, (x, y): (f32, f32), u: f32, badge: bool, on: bool) {
    let rows = bitmap(which);
    let (x0, y0) = (x - 4.5 * u, y - 4.5 * u);
    if badge {
        let (bx, by) = (x0 - 2.0 * u, y0 - 2.0 * u);
        let n = 13;
        let corner = |i: usize, j: usize| (i == 0 || i == n - 1) && (j == 0 || j == n - 1);
        for j in 0..n {
            for i in 0..n {
                if corner(i, j) {
                    continue;
                }
                let edge = i == 0 || j == 0 || i == n - 1 || j == n - 1;
                cv.rect(
                    bx + (i + 1) as f32 * u,
                    by + (j + 1) as f32 * u,
                    u,
                    u,
                    &Paint::Solid(SHADOW),
                );
                let c = match (edge, on) {
                    (true, true) => GOLD,
                    (true, false) => BORDER,
                    _ => PLATE,
                };
                cv.rect(bx + i as f32 * u, by + j as f32 * u, u, u, &Paint::Solid(c));
            }
        }
    }
    let n = rows.len() as f32;
    let (u, x0, y0) = if rows.len() > 9 {
        let p = 9.9 * u / n;
        (p, x - n * p / 2.0, y - n * p / 2.0)
    } else {
        (u, x0, y0)
    };
    for (j, row) in rows.iter().enumerate() {
        for (i, c) in row.bytes().enumerate() {
            if c == b'.' {
                continue;
            }
            if !badge {
                cv.rect(
                    x0 + (i + 1) as f32 * u,
                    y0 + (j + 1) as f32 * u,
                    u,
                    u,
                    &Paint::Solid(SHADOW),
                );
            }
            cv.rect(
                x0 + i as f32 * u,
                y0 + j as f32 * u,
                u,
                u,
                &Paint::Solid(color(c)),
            );
        }
    }
}

/// Le point à la distance `d` le long d'une ligne brisée.
fn point_along(route: &[(f32, f32)], mut d: f32) -> (f32, f32) {
    for p in route.windows(2) {
        let l = (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
        if d <= l && l > 0.0 {
            let t = d / l;
            return (
                p[0].0 + (p[1].0 - p[0].0) * t,
                p[0].1 + (p[1].1 - p[0].1) * t,
            );
        }
        d -= l;
    }
    route.last().copied().unwrap_or((0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_square() {
        for icon in [
            Icon::House,
            Icon::Home,
            Icon::School,
            Icon::Nut,
            Icon::Bag,
            Icon::Robo,
            Icon::Badge,
            Icon::Dojo,
            Icon::Tree,
            Icon::Flask,
            Icon::Mountain,
            Icon::Bed,
            Icon::Tent,
            Icon::Trophy,
            Icon::Doc,
            Icon::Cave,
            Icon::City,
            Icon::Island,
            Icon::Unknown,
            Icon::Dot,
        ] {
            let rows = bitmap(icon);
            assert!(matches!(rows.len(), 9 | 16), "{icon:?}");
            assert!(rows.iter().all(|row| row.len() == rows.len()), "{icon:?}");
        }
    }

    #[test]
    fn every_language_names_the_places() {
        for lang in Language::ALL {
            assert_eq!(
                title(View::Region(RegionId::Town), Language::German),
                "MITTHERZ"
            );
            assert!(!place_name("sta_lobby", lang).is_empty());
            assert!(district("all_map002", lang).is_some());
        }
        assert_eq!(
            place_name("all_map005", Language::Italian),
            "Verso Poggiovilla"
        );
        assert_eq!(
            pretty(title(View::Region(RegionId::Kazama), Language::Spanish)),
            "Pikochiko"
        );
        // Les maisons des amis ont leur nom dans chaque langue, pas « Maison », et la petite
        // icône des maisons.
        for house in ["saki_house", "tohru_house", "hina_house", "tomo_house"] {
            for lang in Language::ALL {
                let plain = place_name("general_house00", lang);
                assert_ne!(place_name(house, lang), plain, "{house}");
            }
            assert_eq!(icon_of(house), (Icon::House, 0), "{house}");
        }
        assert_eq!(place_name("tomo_house", Language::French), "Chez Natacha");
    }

    #[test]
    fn titles_read_nicely_under_the_regions() {
        assert_eq!(pretty("ÎLE ENCÉPHALON"), "Île Encéphalon");
        assert_eq!(pretty("MILCŒUR"), "Milcœur");
    }

    #[test]
    fn the_point_along_walks_the_route() {
        let route = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(point_along(&route, 15.0), (10.0, 5.0));
    }
}
