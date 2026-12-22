//! Le HUD « un seul écran » (13.5, amélioration PC ; maquettes validées le 2026-12-14 :
//! `out/maquettes/affichage/hud.html`). À l'écran large, le combat peut se jouer sur l'écran du
//! haut seul : ce que l'écran du bas montre (jauges du gun et de la bomb, pods, vitesse, Fusion
//! pure) est redessiné par-dessus l'image du combat, dans une des quatre dispositions choisies
//! par le joueur ([`HudStyle`]).
//!
//! Image : on ne déplace pas l'écran du bas ; on recopie ses chiffres sur une feuille
//! transparente qu'on pose sur l'image du combat.
//!
//! Les chiffres sont ceux que le combat calcule pour l'écran du bas ([`Lower`], `[CRA][code lu]`) ;
//! le dessin est le nôtre (une invention du PC, pas une imitation du jeu) : des formes aux bords
//! lissés, à la finesse de la haute définition. Les pictogrammes, les couleurs des jauges et la
//! police viennent de la ROM.

use hadron_formats::Font;
use hadron_rom::Rom;
use serde::{Deserialize, Serialize};

use crate::hud2d::{Gauge, Lower};

/// L'image du combat au large, en pixels DS (`screen::WIDE_WIDTH` × 192).
const W: f32 = 342.0;
const H: f32 = 192.0;
/// La hauteur de la bande (dispositions [`HudStyle::Band`] et [`HudStyle::BandOver`]).
pub const BAND: u32 = 22;

/// La disposition du HUD des combats au large (réglage `hud`) : le haut seul, le HUD dessiné dans
/// l'image. Les combats eux-mêmes se mettent en 16:9 ou aux deux écrans de la DS dans l'onglet
/// 16:9 seul ([`crate::enhancements::WidePart::Battles`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudStyle {
    /// 4 : une bande de 22 pixels sous l'arène, à elle (l'arène rapetisse un peu). (`ds`, l'ancien
    /// choix de l'écran du bas, retiré le 2026-12-21 : se lit comme elle.)
    #[default]
    #[serde(alias = "ds")]
    Band,
    /// 4 bis : la même bande, posée en transparence sur le bas de l'arène.
    BandOver,
    /// 3 : une colonne d'hexagones à gauche, la Fusion en décagone, la vitesse dessous.
    Column,
    /// 6 : des plaques en biais sur une ligne en bas, comme les étiquettes P1 et P2.
    Plates,
}

impl HudStyle {
    /// Toutes, dans l'ordre du menu.
    pub const ALL: [HudStyle; 4] = [
        HudStyle::Band,
        HudStyle::BandOver,
        HudStyle::Column,
        HudStyle::Plates,
    ];

    /// Son nom dans le menu (en anglais ; traduit par `menu_text`).
    pub fn name(self) -> &'static str {
        match self {
            HudStyle::Band => "Band",
            HudStyle::BandOver => "Band over",
            HudStyle::Column => "Column",
            HudStyle::Plates => "Plates",
        }
    }

    /// Ses éléments se retirent un par un (3 et 6, choix du développeur).
    pub fn has_items(self) -> bool {
        matches!(self, HudStyle::Column | HudStyle::Plates)
    }
}

/// Un élément du HUD, dans l'ordre où les dispositions 3 et 6 les rangent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Gun,
    Bomb,
    Pod,
    Fusion,
    Speed,
}

impl Item {
    pub const ALL: [Item; 5] = [Item::Gun, Item::Bomb, Item::Pod, Item::Fusion, Item::Speed];
}

/// Les éléments montrés dans les dispositions 3 et 6 (réglage `[hud_items]` ; tous par défaut).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudItems {
    pub gun: bool,
    pub bomb: bool,
    pub pod: bool,
    pub fusion: bool,
    pub speed: bool,
}

impl Default for HudItems {
    fn default() -> Self {
        Self {
            gun: true,
            bomb: true,
            pod: true,
            fusion: true,
            speed: true,
        }
    }
}

impl HudItems {
    const NONE: Self = Self {
        gun: false,
        bomb: false,
        pod: false,
        fusion: false,
        speed: false,
    };

    /// L'interrupteur de `item`.
    pub fn get_mut(&mut self, item: Item) -> &mut bool {
        match item {
            Item::Gun => &mut self.gun,
            Item::Bomb => &mut self.bomb,
            Item::Pod => &mut self.pod,
            Item::Fusion => &mut self.fusion,
            Item::Speed => &mut self.speed,
        }
    }

    pub fn get(mut self, item: Item) -> bool {
        *self.get_mut(item)
    }
}

/// Une jauge d'arme : sa part restante (0 à 1) et si c'est une attente (le jeu la dessine
/// alors en rouge, cellule 6 au lieu de 5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub fill: f32,
    pub waiting: bool,
}

impl Bar {
    fn of(gauge: Gauge) -> Self {
        let fill = if gauge.total != 0 {
            (gauge.left as f32 / gauge.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            fill,
            waiting: gauge.waiting,
        }
    }
}

/// La jauge de la Fusion pure : sa part remplie, vivante ou éteinte (montrée sans se remplir :
/// dessinée en gris), pleine (ses contours blanchissent en pulsant, à la place de « Tap for
/// Soulboost »).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FusionGauge {
    pub fill: f32,
    pub live: bool,
    pub full: bool,
}

/// Une étiquette P1/P2 dessinée seule par le moteur du haut (13.5, réglage `label_size`) : la
/// feuille du HUD la repose, réduite autour de `anchor` (les pieds du Robo à l'écran,
/// `Label::x`, `Label::y`), en pixels DS de l'image 4:3.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelImage {
    pub anchor: (i32, i32),
    /// Son coin en haut à gauche et sa taille.
    pub left: i32,
    pub top: i32,
    pub w: usize,
    pub h: usize,
    /// Ses pixels (`None` : rien), ligne par ligne.
    pub px: Vec<Option<[u8; 3]>>,
    /// La luminosité de l'écran (`MASTER_BRIGHT`) : l'étiquette suit les fondus.
    pub bright: u16,
    pub place: Place,
}

/// Où la feuille pose une [`LabelImage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Une étiquette P1/P2 : réduite autour des pieds de son Robo.
    Robo,
    /// « START Back » (l'entraînement) : calé dans le coin en haut à droite de l'image large, à
    /// [`START_BACK_SIZE`].
    StartBack,
    /// La pendule : à sa taille, aussi loin du bord droit de l'image large que de celui de la DS.
    Clock,
}

/// La série de la survie que le HUD montre : les victoires, la récompense acquise (centimes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurviveScore {
    pub wins: i32,
    pub cents: i32,
}

/// La taille de « START Back » au large, et sa distance aux deux bords (en pixels DS).
const START_BACK_SIZE: f32 = 0.5;
const START_BACK_MARGIN: f32 = 4.0;
/// La hauteur du compteur d'images (réglage `fps_counter`), au coin en haut à droite : ce qui y est
/// calé descend d'autant.
const FPS_COUNTER: f32 = 7.0;

/// Ce que le HUD montre à un tour : les chiffres de l'écran du bas, et les étiquettes P1/P2
/// réduites.
#[derive(Clone, Debug, PartialEq)]
pub struct HudValues {
    /// Les chiffres du tableau des pièces sont là (sinon un panneau à la place, la survie : les
    /// étiquettes seules, l'écran du bas gardé).
    pub board: bool,
    pub gun: Bar,
    pub bomb: Bar,
    /// Les pods : combien en vol au plus, combien on peut encore en lancer.
    pub pods: (i32, i32),
    /// La vitesse affichée (`hm/s`).
    pub speed: i32,
    /// `None` : le combat ne montre pas la jauge.
    pub fusion: Option<FusionGauge>,
    /// Un combat de la survie : sa série (sur la DS, le panneau qui remplace le tableau des pièces).
    pub survive: Option<SurviveScore>,
    /// Le rêve de l'histoire : les boutons et ce qu'ils font (sur la DS, le panneau des touches qui
    /// remplace le tableau des pièces) ; vide ailleurs.
    pub keys: Vec<(String, String)>,
    /// Une démo (un clic n'importe où la coupe, comme le stylet), et « Touch to Start!! » allumé.
    pub demo: bool,
    pub to_start: bool,
    /// La part montrée de la feuille (les fondus du rêve et des démos).
    pub light: f32,
    pub labels: Vec<LabelImage>,
}

impl HudValues {
    /// Les étiquettes seules (un panneau à la place du tableau des pièces).
    pub fn labels_only(labels: Vec<LabelImage>) -> Self {
        let empty = Bar {
            fill: 0.0,
            waiting: false,
        };
        Self {
            board: false,
            gun: empty,
            bomb: empty,
            pods: (0, 0),
            speed: 0,
            fusion: None,
            survive: None,
            keys: Vec::new(),
            demo: false,
            to_start: false,
            light: 1.0,
            labels,
        }
    }

    /// Les chiffres que l'écran du bas montre à ce tour.
    pub fn of(lower: &Lower) -> Self {
        let f = &lower.fusion;
        Self {
            board: true,
            survive: None,
            keys: Vec::new(),
            demo: false,
            to_start: false,
            light: 1.0,
            labels: Vec::new(),
            gun: Bar::of(lower.gun),
            bomb: Bar::of(lower.bomb),
            pods: lower.pods,
            speed: lower.speed,
            fusion: f.shown.then(|| FusionGauge {
                // Le taux du jeu (8.8, 256 = pleine), celui des 10 segments du bas.
                fill: if f.max > 0 {
                    (f.rate() as f32 / 256.0).clamp(0.0, 1.0)
                } else {
                    0.0
                },
                live: f.active,
                full: f.active && f.full(),
            }),
        }
    }
}

/// Une couleur : rouge, vert, bleu, opacité, de 0 à 1.
pub(crate) type Color = [f32; 4];

const fn rgb(c: u32) -> Color {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        1.0,
    ]
}

const fn alpha(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], a]
}

/// Les couleurs des maquettes.
const TRACK: Color = rgb(0x0e1e2a);
const CYAN: Color = rgb(0x7fe3f0);
const CYAN_DIM: Color = rgb(0x2c7f96);
const NAVY: Color = rgb(0x081428);
const DARK: Color = rgb(0x06101c);
const INK: Color = rgb(0xfbfbfb);

/// Une peinture : une couleur, ou un dégradé vertical de `y0` à `y1` (pixels DS).
pub(crate) enum Paint<'a> {
    Solid(Color),
    Grad(f32, f32, &'a [(f32, Color)]),
}

impl Paint<'_> {
    /// Son empreinte, mêlée à `h`.
    fn print(&self, h: u64) -> u64 {
        match self {
            Paint::Solid(c) => print_floats(h, *c),
            Paint::Grad(y0, y1, stops) => {
                let stops = stops
                    .iter()
                    .flat_map(|(at, c)| [*at, c[0], c[1], c[2], c[3]]);
                print_floats(h, [*y0, *y1].into_iter().chain(stops))
            }
        }
    }

    fn at(&self, y: f32) -> Color {
        match self {
            Paint::Solid(c) => *c,
            Paint::Grad(y0, y1, stops) => {
                let t = ((y - y0) / (y1 - y0)).clamp(0.0, 1.0);
                let mut prev = stops[0];
                for &(at, c) in stops.iter() {
                    if t <= at {
                        let span = at - prev.0;
                        let k = if span > 0.0 { (t - prev.0) / span } else { 1.0 };
                        return std::array::from_fn(|i| prev.1[i] + (c[i] - prev.1[i]) * k);
                    }
                    prev = (at, c);
                }
                prev.1
            }
        }
    }
}

/// Le poids d'un point à la distance `x` (en pixels) dans la cubique de Mitchell et Netravali
/// (B = C = 1/3).
fn mitchell(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (7.0 * x * x * x - 12.0 * x * x + 16.0 / 3.0) / 6.0
    } else if x < 2.0 {
        (-7.0 / 3.0 * x * x * x + 12.0 * x * x - 20.0 * x + 32.0 / 3.0) / 6.0
    } else {
        0.0
    }
}

/// La couleur de l'image `rgba` (`width` pixels de large) au point (u, v), un pixel de l'image en
/// couvrant `size` de l'écran : deux voisins ne se mêlent que sur le pixel de leur frontière.
fn texel_at(rgba: &[u8], width: usize, (u, v): (f32, f32), size: (f32, f32)) -> [f32; 4] {
    let height = rgba.len() / 4 / width.max(1);
    let texel = |x: i64, y: i64| -> [f32; 4] {
        let (x, y) = (
            x.clamp(0, width as i64 - 1) as usize,
            y.clamp(0, height as i64 - 1) as usize,
        );
        let p = &rgba[4 * (y * width + x)..][..4];
        [0, 1, 2, 3].map(|i| f32::from(p[i]) / 255.0)
    };
    let tight = |k: f32, n: f32| ((k - 0.5) * n + 0.5).clamp(0.0, 1.0);
    let (fu, fv) = (u.floor(), v.floor());
    let (ku, kv) = (tight(u - fu, size.0), tight(v - fv, size.1));
    let (iu, iv) = (fu as i64, fv as i64);
    let mut acc = [0.0f32; 4];
    for (tx, ty, k) in [
        (iu, iv, (1.0 - ku) * (1.0 - kv)),
        (iu + 1, iv, ku * (1.0 - kv)),
        (iu, iv + 1, (1.0 - ku) * kv),
        (iu + 1, iv + 1, ku * kv),
    ] {
        let t = texel(tx, ty);
        // Les couleurs pesées par leur opacité (pas de liseré sombre au bord).
        for i in 0..3 {
            acc[i] += t[i] * t[3] * k;
        }
        acc[3] += t[3] * k;
    }
    let a = acc[3];
    if a > 0.0 {
        [acc[0] / a, acc[1] / a, acc[2] / a, a]
    } else {
        [0.0; 4]
    }
}

/// Un pictogramme détouré : ses pixels (`None` : rien), à part et cerné de sombre.
#[derive(Clone, Debug)]
struct Icon {
    w: usize,
    h: usize,
    plain: Vec<Option<Color>>,
    outlined: Vec<Option<Color>>,
}

/// Ce que le HUD lit dans la ROM : la police, les pictogrammes du gun, de la bomb et du pod
/// (cellules 0, 1 et 2 de `battle/2d_down.lz`), les couleurs des jauges (cellules 5 et 6).
pub struct HudArt {
    pub(crate) font: Font,
    icons: [Icon; 3],
    /// La jauge, normale puis en attente.
    bars: [Color; 2],
    /// Les trois chiffons de l'établi (13.6) : *Normal*, *Super*, *Dirty*.
    cloths: [ClothArt; 3],
    /// Les icônes en ligne du texte (la tête de mort des pièces « Illegal », le diamant des
    /// Carat) : RGBA, 16 × 16 chacune, par numéro.
    inline: Vec<Vec<u8>>,
    /// L'icône « Touch to Start!! » des démos (13.6), dans la langue de la ROM.
    pub(crate) to_start: hadron_formats::Picture,
    /// Les images des deux boutiques (13.6).
    pub(crate) shops: [ShopSprites; 2],
    /// L'icône et le titre de l'écran Items (13.6), dans la langue de la ROM.
    pub(crate) items: [HudSheet; 2],
    /// L'icône, le titre et les six onglets de Battle Data (13.6), de même.
    pub(crate) records: [HudSheet; 8],
    /// L'icône et le titre de Notes (13.6), de même.
    pub(crate) notes: [HudSheet; 2],
    /// Les images des résultats de l'arcade (13.6), de même.
    pub(crate) score: ScoreSheets,
    /// Les images de la scène de fin (13.6), de même.
    pub(crate) ending: EndSheets,
    /// L'icône et le titre de l'écran du nom (13.6), de même.
    pub(crate) name_entry: [HudSheet; 2],
    /// Le logo, les boutons du titre et l'avis des logos (13.6), de même.
    pub(crate) title: crate::title_wide::TitleSheets,
    /// Les images de l'escalier de la survie (13.6), de même.
    pub(crate) stairs: StairsSheets,
    /// Les mots des boutons de l'écran d'avant-combat (13.6), de même
    /// ([`crate::garage_hud::ReadyWord`]).
    pub(crate) ready: [HudSheet; 5],
    /// Les images de *Mission Battle* (13.6), de même.
    pub(crate) missions: MissionSheets,
    /// Les images de System (13.6), de même.
    pub(crate) system: SystemSheets,
    /// Celles de « à suivre » et de l'effacement des données (13.6), de même.
    pub(crate) closing: ClosingSheets,
}

/// Les icônes en ligne de `msg/font.lz` (128 octets chacune : quatre tuiles de 16 couleurs, en
/// haut puis en bas), dans la deuxième palette de la police (la palette des lettres + 1).
fn inline_icons(rom: &Rom) -> anyhow::Result<Vec<Vec<u8>>> {
    let sheet = hadron_assets::load_text_icons(rom)?;
    let file = hadron_assets::plain_file(rom, "msg/font.lz/font.NCLR")?;
    let colors = hadron_formats::read_palette(&file)?.colors;
    let channel = |c: u16, shift: u32| {
        let five = (c >> shift & 0x1F) as u8;
        five << 3 | five >> 2
    };
    Ok((sheet.as_chunks::<128>().0.iter())
        .map(|icon| {
            let mut rgba = vec![0; 4 * 256];
            for (k, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (k % 16, k / 16);
                let tile = y / 8 * 2 + x / 8;
                let byte = icon[tile * 32 + y % 8 * 4 + x % 8 / 2];
                let index = usize::from(if x % 2 == 0 { byte & 0xF } else { byte >> 4 });
                if let (1.., Some(&c)) = (index, colors.get(16 + index)) {
                    *px = [channel(c, 0), channel(c, 5), channel(c, 10), 255];
                }
            }
            rgba
        })
        .collect())
}

/// Un chiffon de l'établi tel que la ROM le range : toutes ses images à la suite, une cellule.
struct ClothArt {
    tiles: hadron_formats::Tiles,
    bank: hadron_formats::CellBank,
    palette: hadron_formats::Palette,
}

/// Les vues du cube de l'écriture (`versus/cube.lz`, chaque cellule d'`obj_128.NCER`), avec le
/// coin de chacune par rapport à l'origine de sa cellule.
pub fn save_cube_views(rom: &Rom) -> anyhow::Result<Vec<(HudSheet, (i32, i32))>> {
    let cube = ShopBank::open(
        rom,
        "versus/cube.lz",
        "obj_128.NCER",
        "obj.NCGR",
        "obj.NCLR",
    )?;
    (0..cube.bank.cells.len()).map(|n| cube.placed(n)).collect()
}

/// Une image du jeu prête à poser : RGBA, opacité non prémultipliée.
#[derive(Clone, Debug, Default)]
pub struct HudSheet {
    pub(crate) rgba: Vec<u8>,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

impl HudSheet {
    /// L'image `rgba` de `w` pixels de large, rognée à ses pixels peints ; vide si elle n'en a pas.
    pub(crate) fn trimmed(rgba: &[u8], w: usize) -> Self {
        Self::placed(rgba.as_chunks::<4>().0, w).0
    }

    /// La même, et le coin gardé.
    pub(crate) fn placed(pixels: &[[u8; 4]], w: usize) -> (Self, (usize, usize)) {
        let (mut x0, mut y0, mut x1, mut y1) = (w, pixels.len(), 0, 0);
        for (k, _) in pixels.iter().enumerate().filter(|(_, p)| p[3] > 0) {
            let (x, y) = (k % w, k / w);
            (x0, y0) = (x0.min(x), y0.min(y));
            (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
        }
        if x0 >= x1 {
            return Default::default();
        }
        let rgba = (y0..y1)
            .flat_map(|y| pixels[y * w + x0..y * w + x1].iter().flatten())
            .copied()
            .collect();
        let sheet = Self {
            rgba,
            width: x1 - x0,
            height: y1 - y0,
        };
        (sheet, (x0, y0))
    }

    /// Le dernier morceau de l'image : ce qui suit sa dernière colonne vide.
    fn last_piece(&self) -> Self {
        let pixels = self.rgba.as_chunks::<4>().0;
        let w = self.width.max(1);
        let empty = |x: usize| pixels.iter().skip(x).step_by(w).all(|p| p[3] == 0);
        let from = (0..w).rev().find(|&x| empty(x)).map_or(0, |x| x + 1);
        let kept: Vec<[u8; 4]> = (pixels.iter().enumerate())
            .map(|(k, p)| if k % w < from { [0; 4] } else { *p })
            .collect();
        Self::placed(&kept, w).0
    }

    /// La même, ses lettres écartées de `gap` colonnes vides au plus : les images anglaises écrivent
    /// « H   P ».
    fn tightened(&self, gap: usize) -> Self {
        let pixels = self.rgba.as_chunks::<4>().0;
        let w = self.width.max(1);
        let empty = |x: usize| pixels.iter().skip(x).step_by(w).all(|p| p[3] == 0);
        let mut run = 0;
        let kept: Vec<usize> = (0..self.width)
            .filter(|&x| {
                run = if empty(x) { run + 1 } else { 0 };
                run <= gap
            })
            .collect();
        let rgba = (pixels.chunks(w))
            .flat_map(|row| kept.iter().flat_map(|&x| row[x]))
            .collect();
        Self {
            rgba,
            width: kept.len(),
            height: self.height,
        }
    }

    /// La même, entourée de `n` pixels vides.
    pub(crate) fn padded(&self, n: usize) -> Self {
        let (width, height) = (self.width + 2 * n, self.height + 2 * n);
        let mut rgba = vec![0; 4 * width * height];
        for (y, row) in self.rgba.chunks_exact(4 * self.width.max(1)).enumerate() {
            let at = 4 * ((y + n) * width + n);
            rgba[at..at + row.len()].copy_from_slice(row);
        }
        Self {
            rgba,
            width,
            height,
        }
    }

    /// L'image agrandie `k` fois, ses pixels en carrés francs (comme [`Canvas::image`]).
    pub(crate) fn enlarged(&self, k: f32) -> Self {
        let size = |n: usize| (n as f32 * k).round() as usize;
        let (width, height) = (size(self.width), size(self.height));
        let mut rgba = Vec::with_capacity(4 * width * height);
        for y in 0..height {
            for x in 0..width {
                let (u, v) = ((x as f32 + 0.5) / k - 0.5, (y as f32 + 0.5) / k - 0.5);
                let c = texel_at(&self.rgba, self.width, (u, v), (k, k));
                rgba.extend(c.map(|v| (v * 255.0 + 0.5) as u8));
            }
        }
        Self {
            rgba,
            width,
            height,
        }
    }

    /// L'image agrandie `k` fois, sans escaliers : lissée (cubique de Mitchell), puis ses contours
    /// resserrés entre les deux couleurs qu'ils séparent (sinon, ils seraient flous).
    ///
    /// Image : un dessin repassé au feutre. On floute d'abord les marches, puis on retrace le bord
    /// à mi-chemin des deux couleurs voisines.
    pub(crate) fn refined(&self, k: f32) -> Self {
        let (w, h) = (self.width, self.height);
        let premultiplied = |p: &[u8; 4]| -> Color {
            let a = f32::from(p[3]) / 255.0;
            let c = |v: u8| f32::from(v) / 255.0 * a;
            [c(p[0]), c(p[1]), c(p[2]), a]
        };
        let source: Vec<Color> = (self.rgba.as_chunks::<4>().0.iter())
            .map(premultiplied)
            .collect();
        // Une passe : chaque ligne de `n` points en donne `out`, rangés en colonne (deux passes
        // remettent l'image à l'endroit).
        let pass = |from: &[Color], n: usize, out: usize| -> Vec<Color> {
            let lines = from.len() / n;
            let mut to = vec![[0.0; 4]; out * lines];
            for i in 0..out {
                let u = (i as f32 + 0.5) / k - 0.5;
                let left = u.floor();
                for d in -1..=2 {
                    let x = (left as i64 + d).clamp(0, n as i64 - 1) as usize;
                    let weight = mitchell(u - left - d as f32);
                    let line = &mut to[i * lines..(i + 1) * lines];
                    for (t, p) in line.iter_mut().zip(from[x..].iter().step_by(n)) {
                        for c in 0..4 {
                            t[c] += p[c] * weight;
                        }
                    }
                }
            }
            to
        };
        let size = |n: usize| (n as f32 * k).round() as usize;
        let (width, height) = (size(w), size(h));
        let soft = pass(&pass(&source, w, width), h, height);
        let at = |x: i64, y: i64| {
            let x = x.clamp(0, width as i64 - 1) as usize;
            soft[y.clamp(0, height as i64 - 1) as usize * width + x]
        };
        // Le plus clair et le plus sombre à un pixel de l'image d'origine à la ronde.
        let weigh = |p: &Color| 0.5 * p[0] + p[1] + 0.3 * p[2] + 1.2 * p[3];
        let (r, d) = ((0.9 * k).round() as i64, (0.64 * k).round() as i64);
        let around = [
            (r, 0),
            (-r, 0),
            (0, r),
            (0, -r),
            (d, d),
            (-d, d),
            (d, -d),
            (-d, -d),
        ];
        let mut rgba = Vec::with_capacity(4 * width * height);
        for y in 0..height as i64 {
            for x in 0..width as i64 {
                let p = at(x, y);
                let (mut low, mut high) = ((weigh(&p), p), (weigh(&p), p));
                for (i, j) in around {
                    let q = at(x + i, y + j);
                    let v = weigh(&q);
                    if v < low.0 {
                        low = (v, q);
                    }
                    if v > high.0 {
                        high = (v, q);
                    }
                }
                let c = if high.0 - low.0 > 1e-3 {
                    let t = (weigh(&p) - low.0) / (high.0 - low.0);
                    let t = ((t - 0.5) * 1.6 + 0.5).clamp(0.0, 1.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    std::array::from_fn(|i| low.1[i] + (high.1[i] - low.1[i]) * t)
                } else {
                    p
                };
                let a = c[3].clamp(0.0, 1.0);
                let over = if a > 0.0 { 1.0 / a } else { 0.0 };
                let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                rgba.extend([
                    byte(c[0] * over),
                    byte(c[1] * over),
                    byte(c[2] * over),
                    byte(a),
                ]);
            }
        }
        Self {
            rgba,
            width,
            height,
        }
    }

    /// L'image réduite pour tenir dans `w` × `h` pixels (jamais agrandie) : chaque pixel est la
    /// moyenne de ceux qu'il couvre, pesés par leur opacité.
    pub(crate) fn reduced(&self, (w, h): (f32, f32)) -> Self {
        let k = (w / self.width.max(1) as f32)
            .min(h / self.height.max(1) as f32)
            .min(1.0);
        let size = |n: usize| ((n as f32 * k).round() as usize).clamp(n.min(1), n);
        let (width, height) = (size(self.width), size(self.height));
        let mut rgba = Vec::with_capacity(4 * width * height);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 4];
                let mut n = 0;
                let rows = y * self.height / height..((y + 1) * self.height).div_ceil(height);
                for sy in rows {
                    for sx in x * self.width / width..((x + 1) * self.width).div_ceil(width) {
                        let p = &self.rgba[4 * (sy * self.width + sx)..][..4];
                        let a = u32::from(p[3]);
                        for c in 0..3 {
                            sum[c] += u32::from(p[c]) * a;
                        }
                        (sum[3], n) = (sum[3] + a, n + 1);
                    }
                }
                let a = sum[3].max(1);
                rgba.extend([sum[0] / a, sum[1] / a, sum[2] / a, sum[3] / n].map(|v| v as u8));
            }
        }
        Self {
            rgba,
            width,
            height,
        }
    }
}

/// Les images d'une boutique (13.6), dans la langue de la ROM.
#[derive(Default)]
pub(crate) struct ShopSprites {
    pub title: HudSheet,
    pub wood: HudSheet,
    /// La silhouette des rayons, et la pièce allumée de chacun (sa place sur elle).
    pub robo: HudSheet,
    pub lit: Vec<(HudSheet, f32, f32)>,
    /// L'étiquette *NEW* (deux couleurs qui clignotent).
    pub fresh: Vec<HudSheet>,
    /// Les cinq genres de boîtes.
    pub boxes: Vec<HudSheet>,
}

/// Les cellules d'un écran (une boutique, Items).
struct ShopBank {
    bank: hadron_formats::CellBank,
    tiles: hadron_formats::Tiles,
    palette: hadron_formats::Palette,
}

impl ShopBank {
    fn load(rom: &Rom, dir: &str, bank: &str, tiles: &str) -> anyhow::Result<Self> {
        Self::open(
            rom,
            &format!("shop/{dir}/obj.lz"),
            bank,
            tiles,
            "plt_obj.NCLR",
        )
    }

    fn open(
        rom: &Rom,
        archive: &str,
        bank: &str,
        tiles: &str,
        palette: &str,
    ) -> anyhow::Result<Self> {
        let file = |name: &str| hadron_assets::plain_file(rom, &format!("{archive}/{name}"));
        Ok(Self {
            bank: hadron_formats::read_cell_bank(&file(bank)?)?,
            tiles: hadron_formats::read_tiles(&file(tiles)?)?,
            palette: hadron_formats::read_palette(&file(palette)?)?,
        })
    }

    /// La cellule `n` rognée à ses pixels peints, et le coin de l'image par rapport à la place de
    /// la cellule.
    fn placed(&self, n: usize) -> anyhow::Result<(HudSheet, (i32, i32))> {
        let cell = hadron_formats::render_cell(&self.bank, n, &self.tiles, &self.palette)?;
        let w = cell.picture.width as usize;
        let (sheet, (x0, y0)) = HudSheet::placed(&cell.picture.pixels, w);
        let corner = (x0 as i32 - cell.origin_x, y0 as i32 - cell.origin_y);
        Ok((sheet, corner))
    }

    fn sheet(&self, n: usize) -> anyhow::Result<HudSheet> {
        Ok(self.placed(n)?.0)
    }

    /// La cellule `n` dans la palette de 256 couleurs que son premier sprite demande (les palettes
    /// étendues, une après l'autre dans le fichier).
    fn own_sheet(&self, n: usize) -> anyhow::Result<HudSheet> {
        let first = self.bank.cells.get(n).and_then(|c| c.objs.first());
        let number = first.map_or(0, |o| usize::from(o.attributes[2] >> 12));
        let mut palette = self.palette.clone();
        palette.colors = (palette.colors.iter().skip(256 * number).take(256))
            .copied()
            .collect();
        let cell = hadron_formats::render_cell(&self.bank, n, &self.tiles, &palette)?;
        let w = cell.picture.width as usize;
        Ok(HudSheet::placed(&cell.picture.pixels, w).0)
    }
}

/// La vignette de l'arène `file` au choix de l'arène de la borne (64 × 48).
pub(crate) fn arena_thumb(rom: &Rom, file: &str) -> anyhow::Result<HudSheet> {
    let [cells, tiles, palette] = ["NCER", "NCGR", "NCLR"].map(|kind| format!("{file}.{kind}"));
    ShopBank::open(
        rom,
        "versus/stage/stage_thumbnail.lz",
        &cells,
        &tiles,
        &palette,
    )?
    .sheet(0)
}

/// Les images des résultats de l'arcade (13.6), dans la langue de la ROM : celles que posent
/// `ArcadeScreenUpperCells` et `ArcadeResultsLowerCells` ([`crate::arcade_scene`]).
#[derive(Default)]
pub(crate) struct ScoreSheets {
    pub title: HudSheet,
    /// « Lv. » et les numéros des dix parcours.
    pub level: HudSheet,
    pub numbers: [HudSheet; 10],
    pub results: HudSheet,
    /// « BATTLE 1 » à « BATTLE 5 », « PARTS », « TOTAL ».
    pub fights: [HudSheet; 5],
    pub parts: HudSheet,
    pub total: HudSheet,
    /// L'or, l'argent, le bronze : en grand, puis en petit ; la médaille spéciale ; « WON ».
    pub trophies: [HudSheet; 3],
    pub medals: [HudSheet; 3],
    pub special: HudSheet,
    pub won: HudSheet,
    /// Les cinq marques d'une ligne du choix du parcours, par drapeau (1 l'or, 2 l'argent, 3 le
    /// bronze).
    pub marks: [HudSheet; 5],
    /// Le bandeau du classement.
    pub congratulations: HudSheet,
}

impl ScoreSheets {
    fn load(rom: &Rom) -> anyhow::Result<Self> {
        let bank = |n: usize| {
            let [cells, tiles] = [format!("cell_{n}.NCER"), format!("obj_{n}.NCGR")];
            ShopBank::open(rom, "arcade/arcade.lz", &cells, &tiles, "plt_obj.NCLR")
        };
        let (words, sheet, given) = (bank(1)?, bank(2)?, bank(3)?);
        let mut out = Self {
            title: sheet.own_sheet(0x17)?,
            level: sheet.own_sheet(8)?,
            results: words.own_sheet(0x22)?,
            parts: words.own_sheet(7)?,
            total: words.own_sheet(6)?,
            special: words.own_sheet(0x23)?,
            won: words.own_sheet(0x21)?,
            congratulations: given.own_sheet(0)?,
            ..Self::default()
        };
        for (n, number) in out.numbers.iter_mut().enumerate() {
            *number = sheet.own_sheet(10 + n)?;
        }
        for (n, fight) in out.fights.iter_mut().enumerate() {
            *fight = words.own_sheet(8 + n)?;
        }
        for n in 0..3 {
            out.trophies[n] = sheet.own_sheet(0x1E + n)?;
            out.medals[n] = words.own_sheet(0x24 + n)?;
        }
        for (n, mark) in out.marks.iter_mut().enumerate() {
            *mark = sheet.own_sheet(0x18 + n)?;
        }
        Ok(out)
    }
}

/// Les images de l'escalier de la survie (13.6), dans la langue de la ROM : celles de son écran du
/// haut et ses deux boutons ([`crate::stairs_scene`], [`crate::survive_widgets`]).
#[derive(Default)]
pub(crate) struct StairsSheets {
    pub title: HudSheet,
    /// *No*, *Yes* : éteint, allumé.
    pub buttons: [[HudSheet; 2]; 2],
    /// Les grands chiffres et « Defeated ».
    pub digits: [HudSheet; 10],
    pub defeated: HudSheet,
    /// « Reward », le signe de l'argent, les chiffres, le point, la virgule des milliers.
    pub reward: HudSheet,
    pub sign: HudSheet,
    pub prize_digits: [HudSheet; 10],
    pub point: HudSheet,
    pub comma: HudSheet,
}

impl StairsSheets {
    fn load(rom: &Rom) -> anyhow::Result<Self> {
        let open = |archive: &str, cells: &str| {
            ShopBank::open(rom, archive, cells, "obj.NCGR", "obj.NCLR")
        };
        let screen = open("versus/stair/obj.lz", "obj.NCER")?;
        let count = open("versus/survive_cnt.lz", "obj_64.NCER")?;
        let prize = open("versus/survive_prize.lz", "obj_64.NCER")?;
        let mut out = Self {
            title: screen.sheet(6)?,
            buttons: [
                [screen.sheet(0)?, screen.sheet(1)?],
                [screen.sheet(2)?, screen.sheet(3)?],
            ],
            defeated: count.sheet(20)?,
            point: prize.sheet(10)?,
            comma: prize.sheet(11)?,
            reward: prize.sheet(12)?,
            sign: prize.sheet(13)?,
            ..Self::default()
        };
        for n in 0..10 {
            out.digits[n] = count.sheet(n)?;
            out.prize_digits[n] = prize.sheet(n)?;
        }
        Ok(out)
    }
}

/// Les images de la scène de fin (13.6), dans la langue de la ROM : celles du bulletin de l'écran du
/// bas (`obj_s`, [`crate::ending`]) et du ticket de l'arcade.
#[derive(Default)]
pub(crate) struct EndSheets {
    /// « HP », « TIME », « COMBO » ; les rangs S à D ; les chiffres du combo.
    pub labels: [HudSheet; 3],
    pub ranks: [HudSheet; 5],
    pub digits: [HudSheet; 10],
    /// « Illegal Parts Used » ; l'étoile de l'expérience.
    pub illegal: HudSheet,
    pub star: HudSheet,
    /// « MISSION FAILED », puis « MISSION COMPLETE ».
    pub mission: [[HudSheet; 2]; 2],
    /// *No*, *Yes* : éteint, allumé.
    pub buttons: [[HudSheet; 2]; 2],
    /// Les cinq libellés du ticket ; « GAME OVER ».
    pub ticket: [HudSheet; 5],
    pub game_over: HudSheet,
}

impl EndSheets {
    fn load(rom: &Rom) -> anyhow::Result<Self> {
        let archive = hadron_assets::END_LOWER_SPRITES;
        let bank = ShopBank::open(rom, archive, "obj_s.NCER", "obj_s.NCGR", "obj_s.NCLR")?;
        let arcade = ShopBank::open(
            rom,
            "arcade/arcade.lz",
            "cell_1.NCER",
            "obj_1.NCGR",
            "plt_obj.NCLR",
        )?;
        let pair = |a: usize, b: usize| anyhow::Ok([bank.sheet(a)?, bank.sheet(b)?]);
        let mut out = Self {
            illegal: bank.sheet(10)?,
            star: bank.sheet(9)?.last_piece(),
            mission: [pair(0x13, 0x14)?, pair(0x11, 0x12)?],
            buttons: [pair(13, 14)?, pair(15, 16)?],
            game_over: arcade.own_sheet(57)?,
            ..Self::default()
        };
        let runs: [(usize, &mut [HudSheet]); 3] = [
            (6, &mut out.labels),
            (1, &mut out.ranks),
            (21, &mut out.digits),
        ];
        for (first, sheets) in runs {
            for (n, sheet) in sheets.iter_mut().enumerate() {
                *sheet = bank.sheet(first + n)?;
            }
        }
        for (sheet, n) in out.ticket.iter_mut().zip([0, 1, 2, 3, 5]) {
            *sheet = arcade.own_sheet(n)?;
        }
        // décision : « H   P » resserré (choix du développeur, 2026-12-16) ; les écrans de la DS
        // gardent l'écart du jeu.
        for sheet in [&mut out.labels[0], &mut out.ticket[0]] {
            *sheet = sheet.tightened(1);
        }
        Ok(out)
    }
}

/// Les images de l'écran *Mission Battle* (13.6), dans la langue de la ROM.
#[derive(Default)]
pub(crate) struct MissionSheets {
    pub title: HudSheet,
    /// Les pastilles : jamais tentée, tentée, réussie.
    pub marks: [HudSheet; 3],
}

/// Les images de l'écran System (13.6), dans la langue de la ROM : ses cellules
/// (`OptionsMenuDrawCells`), et les fonds de son écran du bas.
#[derive(Default)]
pub(crate) struct SystemSheets {
    pub icon: HudSheet,
    pub title: HudSheet,
    /// Les boutons orange, par valeur : A à E ; *Righty*, *Lefty* ; *NORMAL*, *REAR*.
    pub letters: [HudSheet; 5],
    pub hands: [HudSheet; 2],
    pub cameras: [HudSheet; 2],
    /// Le schéma des touches, depuis [`SYSTEM_PAD_FROM`].
    pub pad: HudSheet,
    /// Les vignettes des deux caméras, refilmées ([`crate::system_scene::camera_views`]), et leurs
    /// noms, allumé puis éteint.
    pub views: [HudSheet; 2],
    pub names: [[HudSheet; 2]; 2],
}

/// Les images de « à suivre » et de l'effacement des données (13.6), dans la langue de la ROM.
#[derive(Default)]
pub(crate) struct ClosingSheets {
    /// « On to the Grand Battles! », agrandi d'avance ([`ClosingSheets::LOGO_SCALE`]).
    pub logo: HudSheet,
    /// Les vues du cube qui tourne, et leur coin par rapport à sa place ; de même à l'effacement.
    pub cube: Vec<(HudSheet, (i32, i32))>,
    pub erase_cube: Vec<(HudSheet, (i32, i32))>,
    pub erase_icon: HudSheet,
    pub erase_title: HudSheet,
    /// Les boutons de l'effacement (`hadron_sim::data_clear::buttons`, depuis le premier).
    pub erase_buttons: [HudSheet; 6],
}

impl ClosingSheets {
    pub const LOGO_SCALE: f32 = 1.25;
    /// La première vue du cube de l'effacement (`Cell_down.NCER`).
    pub const ERASE_CUBE: usize = 9;

    fn load(rom: &Rom) -> anyhow::Result<Self> {
        use hadron_sim::data_clear::buttons::YES_ON;
        let erase = |part: &str| {
            let [cells, tiles] = [format!("Cell_{part}.NCER"), format!("obj_{part}.NCGR")];
            ShopBank::open(
                rom,
                "title/dataclear/dataclear.lz",
                &cells,
                &tiles,
                "plt_obj.NCLR",
            )
        };
        let tobe = ShopBank::open(rom, "tobe/obj.lz", "obj.NCER", "obj.NCGR", "obj.NCLR")?;
        let (up, down) = (erase("up")?, erase("down")?);
        let views = |bank: &ShopBank, first: usize| {
            (first..bank.bank.cells.len())
                .map(|n| bank.placed(n))
                .collect::<anyhow::Result<Vec<_>>>()
        };
        let logo = tobe.sheet(hadron_sim::tobe::LOGO_CELL as usize)?.padded(2);
        let mut out = Self {
            logo: logo.refined(Self::LOGO_SCALE * crate::title_wide::FINE),
            cube: save_cube_views(rom)?,
            erase_cube: views(&down, Self::ERASE_CUBE)?,
            erase_icon: up.sheet(0)?,
            erase_title: up.sheet(1)?,
            ..Self::default()
        };
        for (n, button) in out.erase_buttons.iter_mut().enumerate() {
            *button = down.sheet(YES_ON + n)?;
        }
        Ok(out)
    }
}

/// Le coin du schéma des touches sur l'écran du bas de la DS.
pub(crate) const SYSTEM_PAD_FROM: (usize, usize) = (4, 24);

impl SystemSheets {
    fn load(rom: &Rom) -> anyhow::Result<Self> {
        const ARCHIVE: &str = "scenario/system.lz";
        let open = |part: &str, palette: &str| {
            let [cells, tiles] = ["NCER", "NCGR"].map(|kind| format!("{part}.{kind}"));
            ShopBank::open(rom, ARCHIVE, &cells, &tiles, palette)
        };
        let up = open("system_obj", "system_obj_plt.NCLR")?;
        let down = open("system_obj_down", "system_obj_plt_down.NCLR")?;
        let file = |name: &str| hadron_assets::plain_file(rom, &format!("{ARCHIVE}/{name}"));
        let palette = hadron_formats::read_palette(&file("down_plt.NCLR")?)?;
        // Un morceau (x, y, largeur, hauteur) du fond `map`, ses pixels à l'opacité `a`.
        let part = |map: &str, tiles: &str, [x, y, w, h]: [usize; 4], a: f32| {
            let map = hadron_formats::read_screen(&file(map)?)?;
            let tiles = hadron_formats::read_tiles(&file(tiles)?)?;
            let p = hadron_formats::render_screen(&map, &tiles, &palette)?;
            let rgba = (0..w * h)
                .map(|k| p.pixels[(y + k / w) * p.width as usize + x + k % w])
                .flat_map(|[r, g, b, o]| [r, g, b, (f32::from(o) * a) as u8])
                .collect();
            anyhow::Ok(HudSheet {
                rgba,
                width: w,
                height: h,
            })
        };
        let (x, y) = SYSTEM_PAD_FROM;
        let keys = |map: &str, a: f32| part(map, "system_down_char.NCGR", [x, y, 248, 166], a);
        // Les ombres et les cadres (BG2, mêlé au décor par le jeu), puis les boutons par-dessus.
        let mut pad = keys("system_key_bg1.NSCR", 0.6)?;
        let buttons = keys("system_key_bg0.NSCR", 1.0)?;
        let over = buttons.rgba.as_chunks::<4>().0;
        for (to, from) in pad.rgba.as_chunks_mut::<4>().0.iter_mut().zip(over) {
            if from[3] > 0 {
                *to = *from;
            }
        }
        let mut letters: [HudSheet; 5] = Default::default();
        for (cell, letter) in letters.iter_mut().enumerate() {
            *letter = up.sheet(cell)?;
        }
        Ok(Self {
            icon: up.sheet(0xE)?,
            title: up.sheet(0xD)?,
            letters,
            hands: [up.sheet(8)?, up.sheet(9)?],
            cameras: [up.sheet(7)?, up.sheet(6)?],
            pad,
            views: crate::system_scene::camera_views(rom)?,
            names: [
                [down.sheet(0)?, down.sheet(2)?],
                [down.sheet(1)?, down.sheet(3)?],
            ],
        })
    }
}

impl ShopSprites {
    /// Les images des deux boutiques (pièces, dioramas) : les cellules que leurs écrans posent
    /// (`PartsShopDrawShelves`, `PartsShopDrawList`, `ItemShopDraw`).
    fn load(rom: &Rom) -> anyhow::Result<[Self; 2]> {
        let shelves = ShopBank::load(rom, "parts_shop", "Cell1.NCER", "obj1.NCGR")?;
        let list = ShopBank::load(rom, "parts_shop", "Cell2.NCER", "obj2.NCGR")?;
        let items = ShopBank::load(rom, "item_shop", "Cell0.NCER", "obj.NCGR")?;
        let (robo, (rx, ry)) = shelves.placed(0)?;
        // Les places du Robo et de la pièce de chaque rayon (`PartsShopDrawShelves`).
        const ROBO_AT: (i32, i32) = (0xD7, 0x50);
        const LIT_AT: [(i32, i32); 6] = [
            (0xD7, 0x50),
            (0xC7, 0x50),
            (0xE7, 0x50),
            (0xD7, 0x30),
            (0xD7, 0x68),
            (0xD7, 0x78),
        ];
        let lit = (LIT_AT.iter().enumerate())
            .map(|(k, &(x, y))| {
                let (sheet, (dx, dy)) = shelves.placed(k + 1)?;
                let x = x + dx - (ROBO_AT.0 + rx);
                let y = y + dy - (ROBO_AT.1 + ry);
                Ok((sheet, x as f32, y as f32))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok([
            Self {
                title: shelves.sheet(0x21)?,
                wood: shelves.sheet(0x1D)?,
                robo,
                lit,
                fresh: vec![list.sheet(0x17)?, list.sheet(0x1A)?],
                boxes: Vec::new(),
            },
            Self {
                title: items.sheet(0xD)?,
                wood: items.sheet(4)?,
                boxes: (0..5)
                    .map(|kind| items.sheet(0xE + 0x10 * kind))
                    .collect::<anyhow::Result<_>>()?,
                ..Self::default()
            },
        ])
    }
}

impl HudArt {
    /// L'icône en ligne n° `number` (RGBA, 16 × 16).
    pub(crate) fn inline(&self, number: usize) -> Option<&[u8]> {
        self.inline.get(number).map(Vec::as_slice)
    }

    /// L'image n° `frame` du chiffon `cloth` (la palette de son usure, s'il en a une), et le
    /// pixel de l'image posé à sa place.
    pub(crate) fn cloth(
        &self,
        cloth: usize,
        frame: usize,
        wear: Option<u16>,
    ) -> Option<hadron_formats::CellPicture> {
        let art = self.cloths.get(cloth)?;
        let at = hadron_assets::CLOTH_FRAME * frame;
        let mut tiles = art.tiles.clone();
        tiles.data = (art.tiles.data.get(at..at + hadron_assets::CLOTH_FRAME)?).to_vec();
        let mut bank = art.bank.clone();
        if let Some(wear) = wear {
            for obj in &mut bank.cells.first_mut()?.objs {
                obj.attributes[2] = (obj.attributes[2] & 0x0FFF) | (wear << 12);
            }
        }
        hadron_formats::render_cell(&bank, 0, &tiles, &art.palette).ok()
    }
}

impl HudArt {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        let file =
            |name: &str| hadron_assets::plain_file(rom, &format!("battle/2d_down.lz/{name}"));
        let tiles = hadron_formats::read_tiles(&file("char.NCGR")?)?;
        let palette = hadron_formats::read_palette(&file("plt.NCLR")?)?;
        let bank = hadron_formats::read_cell_bank(&file("cell.NCER")?)?;
        let cell = |n: usize| -> anyhow::Result<hadron_formats::Picture> {
            Ok(hadron_formats::render_cell(&bank, n, &tiles, &palette)?.picture)
        };
        let [Some(gun), Some(bomb), Some(pod)] =
            [cell(0)?, cell(1)?, cell(2)?].map(|p| cut_icon(&p))
        else {
            anyhow::bail!("pictogrammes du HUD vides");
        };
        // La couleur du milieu de la jauge.
        let middle = |p: hadron_formats::Picture| {
            let px = p.pixels[(p.height / 2 * p.width + p.width / 2) as usize];
            [0, 1, 2, 3].map(|i| f32::from(px[i]) / 255.0)
        };
        let font = hadron_assets::load_pause_art(rom)?.font;
        let cloth = |name: &str| -> anyhow::Result<ClothArt> {
            let file =
                |part: &str| hadron_assets::plain_file(rom, &format!("brush/{name}.lz/obj.{part}"));
            Ok(ClothArt {
                tiles: hadron_formats::read_tiles(&file("NCGR")?)?,
                bank: hadron_formats::read_cell_bank(&file("NCER")?)?,
                palette: hadron_formats::read_palette(&file("NCLR")?)?,
            })
        };
        let start =
            |name: &str| hadron_assets::plain_file(rom, &format!("versus/to_start.lz/{name}"));
        let to_start = hadron_formats::render_cell(
            &hadron_formats::read_cell_bank(&start("obj_64.NCER")?)?,
            0,
            &hadron_formats::read_tiles(&start("obj.NCGR")?)?,
            &hadron_formats::read_palette(&start("obj.NCLR")?)?,
        )?
        .picture;
        let system = ShopBank::open(
            rom,
            "scenario/system.lz",
            "cell.NCER",
            "char.NCGR",
            "plt.NCLR",
        )?;
        // (Les cellules que l'écran Items pose : `items_scene::cells`.)
        let items = [system.sheet(0xC)?, system.sheet(0xB)?];
        // (Celles de Battle Data : `viewer_top::PARTS`, `viewer_top::tabs`.)
        let mut records: [HudSheet; 8] = Default::default();
        for (sheet, cell) in records
            .iter_mut()
            .zip([0x13, 0x1B].into_iter().chain(0x14..))
        {
            *sheet = system.sheet(cell)?;
        }
        let advice = ShopBank::open(
            rom,
            "scenario/advice.lz",
            "cell.NCER",
            "char.NCGR",
            "plt.NCLR",
        )?;
        let notes = [advice.sheet(0xF)?, advice.sheet(0xD)?];
        // (Les cellules de `MissionCheckScene::draw_list`.)
        let mission = ShopBank::open(
            rom,
            "mission/check/mission.lz",
            "Cell0.NCER",
            "obj.NCGR",
            "plt_obj.NCLR",
        )?;
        let words = ShopBank::open(
            rom,
            hadron_assets::ready_screen::READY_OBJ,
            "obj_top_256.NCER",
            "obj_top_256.NCGR",
            "obj_256.NCLR",
        )?;
        let mut ready: [HudSheet; 5] = Default::default();
        for (sheet, word) in ready.iter_mut().zip(crate::garage_hud::ReadyWord::ALL) {
            *sheet = words.sheet(word.cell())?;
        }
        // (Les deux groupes de `name_entry_scene::TOP_GROUPS`.)
        let name = ShopBank::open(
            rom,
            "garage/rename/obj.lz",
            "obj_m.NCER",
            "obj_m.NCGR",
            "obj.NCLR",
        )?;
        Ok(Self {
            font,
            name_entry: [name.sheet(0)?, name.sheet(1)?],
            score: ScoreSheets::load(rom)?,
            ending: EndSheets::load(rom)?,
            stairs: StairsSheets::load(rom)?,
            title: crate::title_wide::TitleSheets::load(rom)?,
            ready,
            to_start,
            notes,
            system: SystemSheets::load(rom)?,
            closing: ClosingSheets::load(rom)?,
            missions: MissionSheets {
                title: mission.sheet(0xF)?,
                marks: [
                    mission.sheet(0x10)?,
                    mission.sheet(0x30)?,
                    mission.sheet(0x50)?,
                ],
            },
            items,
            records,
            shops: ShopSprites::load(rom)?,
            inline: inline_icons(rom)?,
            cloths: [cloth("normal")?, cloth("super")?, cloth("dirty")?],
            icons: [gun, bomb, pod],
            bars: [middle(cell(5)?), middle(cell(6)?)],
        })
    }
}

/// Garde les pixels clairs d'une cellule (le dessin blanc, sans le carré qui l'entoure, comme
/// dans les maquettes), recadrés avec un pixel de marge ; et la même chose cernée de sombre.
fn cut_icon(p: &hadron_formats::Picture) -> Option<Icon> {
    let (pw, ph) = (p.width as usize, p.height as usize);
    let on = |x: usize, y: usize| {
        let c = p.pixels[y * pw + x];
        c[3] != 0 && c[0].min(c[1]).min(c[2]) > 150
    };
    let lit: Vec<(usize, usize)> = (0..ph)
        .flat_map(|y| (0..pw).map(move |x| (x, y)))
        .filter(|&(x, y)| on(x, y))
        .collect();
    let x0 = lit.iter().map(|p| p.0).min()?;
    let x1 = lit.iter().map(|p| p.0).max()?;
    let y0 = lit.iter().map(|p| p.1).min()?;
    let y1 = lit.iter().map(|p| p.1).max()?;
    let (w, h) = (x1 - x0 + 3, y1 - y0 + 3);
    let mut plain = vec![None; w * h];
    let mut outlined = vec![None; w * h];
    for &(x, y) in &lit {
        let (ix, iy) = (x - x0 + 1, y - y0 + 1);
        let c = p.pixels[y * pw + x];
        plain[iy * w + ix] =
            Some([0, 1, 2, 3].map(|i| if i == 3 { 1.0 } else { f32::from(c[i]) / 255.0 }));
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let (nx, ny) = ((ix as i32 + dx) as usize, (iy as i32 + dy) as usize);
                outlined[ny * w + nx] = Some(DARK);
            }
        }
    }
    for (o, p) in outlined.iter_mut().zip(&plain) {
        if p.is_some() {
            *o = *p;
        }
    }
    Some(Icon {
        w,
        h,
        plain,
        outlined,
    })
}

/// La feuille du HUD : `scale` pixels par pixel DS, `band` lignes DS sous l'image (la
/// disposition 4), des couleurs à opacité prémultipliée.
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    scale: f32,
    /// Un décalage vertical, en pixels DS (la bande posée sur l'arène : −22).
    dy: f32,
    /// La réduction du dessin (réglage `hud_size`) autour du point `anchor` (pixels DS) : un
    /// élément garde son coin ancré, le reste se rapproche de lui.
    zoom: f32,
    anchor: (f32, f32),
    /// Les pixels, par bandes de [`BAND_ROWS`] lignes : chacune se repeint, et se prête à un autre
    /// fil, sans les autres.
    bands: Vec<Vec<Color>>,
    /// La zone peinte (x et y de début, de fin exclue) : seule elle est convertie.
    painted: Option<[u32; 4]>,
    /// Le passage à blanc ([`Self::redraw`]) : rien n'est peint, chaque bande prend l'empreinte de ce
    /// qui la toucherait.
    looking: bool,
    prints: Vec<u64>,
    /// Les empreintes de ce que la feuille montre ; `None` : tout est à repeindre et à renvoyer.
    shown: Option<Vec<u64>>,
    /// Les bandes à peindre (toutes, hors de [`Self::redraw`]).
    live: Vec<bool>,
    /// La feuille convertie ([`Self::convert`]), gardée d'un tour à l'autre.
    bytes: Vec<u8>,
    /// La zone peinte au tour d'avant : ce qui n'y est plus s'efface aussi chez la fenêtre.
    last: Option<[u32; 4]>,
    /// La zone qui a changé au dernier [`Self::redraw`].
    changed: [u32; 4],
    /// La couverture d'une ligne en cours de remplissage (une case par pixel).
    row: Vec<f32>,
    /// Ce qui change de couverture d'un pixel au suivant : l'intérieur d'une forme, couvert d'un
    /// bord à l'autre, n'y coûte que ses deux bouts.
    steps: Vec<f32>,
    /// Sa largeur en pixels DS : celle de l'image au large, 342 ; 380 avec la bande dessous
    /// (le 16:9 sans bandes noires, `hd::BAND_WIDTH`).
    ds_width: f32,
}

/// Combien de fils se partagent `bands` bandes de la feuille : un seul pour quelques-unes (en lancer
/// d'autres coûterait plus que le travail).
fn workers(bands: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    (bands / 5).clamp(1, cores.min(8))
}

/// La hauteur d'une bande de la feuille, en lignes.
const BAND_ROWS: u32 = 16;

/// Mêle `a` et `b` à l'empreinte `h` (le produit long replié de wyhash) : une empreinte différente
/// dès qu'un bit ou l'ordre change, à une malchance sur 2⁶⁴ près.
fn mix(h: u64, a: u64, b: u64) -> u64 {
    let wide = u128::from(h ^ a ^ 0xA076_1D64_78BD_642F) * u128::from(b ^ 0xE703_7ED1_A0B4_28DB);
    (wide as u64) ^ ((wide >> 64) as u64)
}

/// L'empreinte d'octets.
fn print_bytes(mut h: u64, bytes: &[u8]) -> u64 {
    let (pairs, rest) = bytes.as_chunks::<16>();
    for p in pairs {
        let word = |at: usize| u64::from_le_bytes(std::array::from_fn(|k| p[at + k]));
        h = mix(h, word(0), word(8));
    }
    for &b in rest {
        h = mix(h, u64::from(b), 1);
    }
    mix(h, bytes.len() as u64, 2)
}

/// L'empreinte de nombres.
fn print_floats(h: u64, values: impl IntoIterator<Item = f32>) -> u64 {
    (values.into_iter()).fold(h, |h, v| mix(h, u64::from(v.to_bits()), 3))
}

impl Canvas {
    /// La taille d'une feuille, en pixels (sans la fabriquer).
    pub(crate) fn size(scale: u32, band: bool) -> (u32, u32) {
        let ds_width = if band {
            crate::hd::BAND_WIDTH
        } else {
            W as u32
        };
        (
            ds_width * scale,
            (H as u32 + if band { BAND } else { 0 }) * scale,
        )
    }

    pub fn new(scale: u32, band: bool) -> Self {
        let ds_width = if band {
            crate::hd::BAND_WIDTH
        } else {
            W as u32
        };
        let (width, height) = (
            ds_width * scale,
            (H as u32 + if band { BAND } else { 0 }) * scale,
        );
        Self {
            width,
            height,
            scale: scale as f32,
            dy: 0.0,
            zoom: 1.0,
            anchor: (0.0, 0.0),
            bands: (0..height.div_ceil(BAND_ROWS))
                .map(|b| BAND_ROWS.min(height - b * BAND_ROWS))
                .map(|rows| vec![[0.0; 4]; (rows * width) as usize])
                .collect(),
            painted: None,
            looking: false,
            prints: vec![0; height.div_ceil(BAND_ROWS) as usize],
            shown: None,
            live: vec![true; height.div_ceil(BAND_ROWS) as usize],
            bytes: Vec::new(),
            last: None,
            changed: [0; 4],
            row: vec![0.0; width as usize],
            steps: vec![0.0; width as usize + 1],
            ds_width: ds_width as f32,
        }
    }

    /// La zone peinte, élargie d'un pixel (les couleurs prolongées) : `[x, y, largeur, hauteur]`.
    pub(crate) fn painted_rect(&self) -> Option<[u32; 4]> {
        let [x0, y0, x1, y1] = self.painted?;
        let (x0, y0) = (x0.saturating_sub(1), y0.saturating_sub(1));
        let (x1, y1) = ((x1 + 1).min(self.width), (y1 + 1).min(self.height));
        Some([x0, y0, x1 - x0, y1 - y0])
    }

    /// La ligne `y` de la feuille (opacité prémultipliée).
    fn line(&self, y: usize) -> &[Color] {
        let (rows, width) = (BAND_ROWS as usize, self.width as usize);
        &self.bands[y / rows][y % rows * width..][..width]
    }

    /// Les octets de la ligne `y`, de la colonne `x0` à la fin de `out` : rouge, vert, bleu (non
    /// prémultipliés), opacité. Un pixel vide prend la couleur d'un voisin peint (son opacité reste
    /// nulle) : la carte graphique, qui agrandit la feuille en lissant, mêle les pixels voisins, et le
    /// noir des pixels vides ferait un liseré sombre autour des formes.
    fn convert_line(&self, y: usize, x0: usize, out: &mut [u8]) {
        let straight = |c: &Color| -> [u8; 4] {
            let a = c[3].clamp(0.0, 1.0);
            let k = if a > 0.0 { 1.0 / a } else { 0.0 };
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            [byte(c[0] * k), byte(c[1] * k), byte(c[2] * k), byte(a)]
        };
        let line = self.line(y);
        let above = y.checked_sub(1).map(|y| self.line(y));
        let below = (y + 1 < self.height as usize).then(|| self.line(y + 1));
        for (x, pixel) in (x0..).zip(out.as_chunks_mut::<4>().0) {
            let c = &line[x];
            if c[3] > 0.0 {
                *pixel = straight(c);
                continue;
            }
            let neighbour = [
                x.checked_sub(1).map(|x| &line[x]),
                line.get(x + 1),
                above.map(|line| &line[x]),
                below.map(|line| &line[x]),
            ]
            .into_iter()
            .flatten()
            .find(|c| c[3] > 0.0);
            *pixel = neighbour.map_or([0; 4], |c| {
                let [r, g, b, _] = straight(c);
                [r, g, b, 0]
            });
        }
    }

    /// Convertit dans [`Self::bytes`] les lignes `rows` (vrai : à refaire), de la colonne `x0` à `x1`.
    fn convert(&mut self, rows: &[bool], (x0, x1): (usize, usize)) {
        let width = 4 * self.width as usize;
        let mut bytes = std::mem::take(&mut self.bytes);
        bytes.resize(width * self.height as usize, 0);
        let sheet = &*self;
        let line = |y: usize, line: &mut [u8]| {
            sheet.convert_line(y, x0, &mut line[4 * x0..4 * x1]);
        };
        let todo = (bytes.chunks_exact_mut(width).enumerate()).filter(|(y, _)| rows[*y]);
        let mut todo: Vec<_> = todo.collect();
        let share = todo
            .len()
            .div_ceil(workers(todo.len() / BAND_ROWS as usize));
        if share >= todo.len() {
            for (y, pixels) in todo {
                line(y, pixels);
            }
        } else {
            std::thread::scope(|scope| {
                for part in todo.chunks_mut(share) {
                    scope.spawn(|| part.iter_mut().for_each(|(y, pixels)| line(*y, pixels)));
                }
            });
        }
        self.bytes = bytes;
    }

    /// Toute la feuille, 4 octets par pixel.
    #[cfg(test)]
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = vec![0; 4 * (self.width * self.height) as usize];
        for (y, line) in out.chunks_exact_mut(4 * self.width as usize).enumerate() {
            self.convert_line(y, 0, line);
        }
        out
    }

    /// Tout sera repeint et renvoyé au prochain [`Self::redraw`] : la fenêtre montre autre chose que
    /// cette feuille (un autre peintre lui a envoyé la sienne).
    pub(crate) fn forget(&mut self) {
        self.shown = None;
    }

    /// Refait la feuille avec `paint`, en ne repeignant que ce qui change depuis la dernière fois.
    ///
    /// Image : un grand tableau d'affichage. Plutôt que d'effacer et de réécrire tout le tableau pour
    /// une lettre qui clignote, on relit d'abord le texte à voix haute (le passage à blanc : mêmes
    /// gestes, sans peinture) en notant, bande par bande, une empreinte de ce qui s'y pose ; puis on
    /// ne refait que les bandes dont l'empreinte a changé. `paint` est le même aux deux passages : une
    /// bande refaite est celle qu'on aurait peinte avec tout le reste, au pixel près.
    ///
    /// Beaucoup de bandes à refaire se partagent entre plusieurs fils, chacun avec les siennes. Rend ce
    /// que `paint` rend (les zones cliquables). `resend` : renvoyer la feuille entière sans la refaire.
    pub(crate) fn redraw<R>(&mut self, resend: bool, paint: impl Fn(&mut Canvas) -> R + Sync) -> R {
        self.prints.fill(0);
        (self.painted, self.looking) = (None, true);
        self.straighten();
        let result = paint(self);
        self.looking = false;
        let painted = self.painted;
        let everything = self.shown.is_none();
        self.live = match &self.shown {
            Some(shown) => (shown.iter().zip(&self.prints))
                .map(|(a, b)| a != b)
                .collect(),
            None => vec![true; self.prints.len()],
        };
        let count = self.live.iter().filter(|l| **l).count();
        let helpers = workers(count);
        if helpers <= 1 {
            if count > 0 {
                self.paint_live(&paint);
            }
        } else {
            let mut canvases: Vec<Canvas> = (0..helpers).map(|_| self.helper()).collect();
            let live = (0..self.live.len()).filter(|&b| self.live[b]);
            for (k, b) in live.enumerate() {
                let helper = &mut canvases[k % helpers];
                helper.bands[b] = std::mem::take(&mut self.bands[b]);
                helper.live[b] = true;
            }
            // (La langue de l'argent est propre à chaque fil : les montants s'écrivent comme ici.)
            let money = hadron_sim::adventure::scene::money_language();
            std::thread::scope(|scope| {
                for canvas in &mut canvases {
                    scope.spawn(|| {
                        hadron_sim::adventure::scene::set_money_language(money);
                        canvas.paint_live(&paint);
                    });
                }
            });
            for canvas in canvases {
                for (b, band) in canvas.bands.into_iter().enumerate() {
                    if canvas.live[b] {
                        self.bands[b] = band;
                    }
                }
            }
        }
        self.painted = painted;
        // Les lignes à reconvertir : celles des bandes refaites, et leurs voisines (un pixel vide
        // emprunte la couleur du dessus ou du dessous).
        let (w, h) = (self.width, self.height as usize);
        let mut rows = vec![resend || everything; h];
        if !resend {
            let live = |y: usize| self.live[y / BAND_ROWS as usize];
            for (y, row) in rows.iter_mut().enumerate() {
                *row |= live(y) || live(y.saturating_sub(1)) || live((y + 1).min(h - 1));
            }
        }
        let now = self.painted_rect();
        let reach = match (now, self.last) {
            _ if everything => Some((0, w)),
            (Some(a), Some(b)) => Some((a[0].min(b[0]), (a[0] + a[2]).max(b[0] + b[2]))),
            (a, b) => a.or(b).map(|r| (r[0], r[0] + r[2])),
        };
        let (first, last) = (
            rows.iter().position(|r| *r),
            rows.iter().rposition(|r| *r).map(|y| y + 1),
        );
        self.changed = match (first.zip(last), reach) {
            (Some((y0, y1)), Some((x0, x1))) => {
                self.convert(&rows, (x0 as usize, x1 as usize));
                [x0, y0 as u32, x1 - x0, (y1 - y0) as u32]
            }
            _ => [0; 4],
        };
        self.last = now;
        #[cfg(test)]
        self.check(&paint);
        self.shown = Some(self.prints.clone());
        self.live.fill(true);
        result
    }

    /// Le juge de [`Self::redraw`], dans tous les tests des HUD : la feuille refaite par bandes est,
    /// au bit près, celle qu'on peint d'un trait sur une feuille neuve, et ses octets sont ceux de
    /// cette feuille. Une feuille sur seize ; toutes avec `HADRON_CHECK_HUD=1`.
    #[cfg(test)]
    fn check<R>(&self, paint: &(impl Fn(&mut Canvas) -> R + Sync)) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SHEETS: AtomicUsize = AtomicUsize::new(0);
        let turn = (SHEETS.fetch_add(1, Ordering::Relaxed)).is_multiple_of(16);
        if !turn && std::env::var_os("HADRON_CHECK_HUD").is_none() {
            return;
        }
        let mut fresh = Canvas {
            live: vec![true; self.bands.len()],
            bands: self.bands.iter().map(|b| vec![[0.0; 4]; b.len()]).collect(),
            ..self.helper()
        };
        fresh.straighten();
        paint(&mut fresh);
        let bits =
            |band: &[Color]| -> Vec<u32> { (band.iter().flatten()).map(|v| v.to_bits()).collect() };
        for (b, (ours, whole)) in self.bands.iter().zip(&fresh.bands).enumerate() {
            let state = if self.live[b] { "refaite" } else { "gardée" };
            assert!(bits(ours) == bits(whole), "bande {b} ({state})");
        }
        assert!(self.bytes == fresh.to_rgba(), "les octets");
    }

    /// Peint les bandes choisies, effacées d'abord.
    fn paint_live<R>(&mut self, paint: &(impl Fn(&mut Canvas) -> R + Sync)) {
        for (band, _) in (self.bands.iter_mut().zip(&self.live)).filter(|(_, live)| **live) {
            band.fill([0.0; 4]);
        }
        self.straighten();
        paint(self);
    }

    /// Une feuille d'aide de la même taille, sans pixels ni bande à elle.
    fn helper(&self) -> Canvas {
        Canvas {
            bands: vec![Vec::new(); self.bands.len()],
            painted: None,
            looking: false,
            prints: Vec::new(),
            shown: None,
            live: vec![false; self.bands.len()],
            bytes: Vec::new(),
            last: None,
            changed: [0; 4],
            row: vec![0.0; self.row.len()],
            steps: vec![0.0; self.steps.len()],
            ..*self
        }
    }

    /// Les réglages du dessin remis à leur départ.
    fn straighten(&mut self) {
        self.dy = 0.0;
        (self.zoom, self.anchor) = (1.0, (0.0, 0.0));
    }

    /// La zone changée au dernier [`Self::redraw`] et ses octets.
    fn changes(&self) -> ([u32; 4], Vec<u8>) {
        let [x, y, w, h] = self.changed.map(|v| v as usize);
        let width = 4 * self.width as usize;
        let mut rgba = Vec::with_capacity(4 * w * h);
        for row in y..y + h {
            rgba.extend_from_slice(&self.bytes[row * width + 4 * x..][..4 * w]);
        }
        (self.changed, rgba)
    }

    /// La ligne `y` est-elle à peindre ?
    fn wants(&self, y: u32) -> bool {
        self.live[(y / BAND_ROWS) as usize]
    }

    /// Au passage à blanc : `print` marque les bandes que couvre `[x0, y0, x1, y1[`. Rend vrai au
    /// passage à blanc : l'appelant ne peint pas.
    fn note(&mut self, area: [u32; 4], print: impl FnOnce() -> u64) -> bool {
        let [x0, y0, x1, y1] = area;
        if !self.looking {
            return false;
        }
        if x0 < x1 && y0 < y1 {
            self.touch(area);
            let print = print_floats(print(), [self.dy, self.zoom, self.anchor.0, self.anchor.1]);
            let place = [
                u64::from(x0) << 32 | u64::from(y0),
                u64::from(x1) << 32 | u64::from(y1),
            ];
            let print = mix(print, place[0], place[1]);
            for b in y0 / BAND_ROWS..=(y1 - 1) / BAND_ROWS {
                let band = &mut self.prints[b as usize];
                *band = mix(*band, print, 4);
            }
        }
        true
    }

    /// Agrandit la zone peinte au rectangle `[x0, y0, x1, y1[` (une fois par ligne remplie, pas
    /// à chaque pixel).
    fn touch(&mut self, [x0, y0, x1, y1]: [u32; 4]) {
        self.painted = Some(match self.painted {
            None => [x0, y0, x1, y1],
            Some([a, b, c, d]) => [a.min(x0), b.min(y0), c.max(x1), d.max(y1)],
        });
    }

    /// Mélange `c` (opacité non prémultipliée), couvrant `cover` du pixel, par-dessus (la zone
    /// peinte est agrandie par l'appelant, [`Self::touch`]).
    fn blend(&mut self, x: u32, y: u32, c: Color, cover: f32) {
        let a = c[3] * cover;
        if a <= 0.0 {
            return;
        }
        let at = (y % BAND_ROWS * self.width + x) as usize;
        let d = &mut self.bands[(y / BAND_ROWS) as usize][at];
        for i in 0..3 {
            d[i] = c[i] * a + d[i] * (1.0 - a);
        }
        d[3] = a + d[3] * (1.0 - a);
    }

    /// Les pixels `[x0, x1[` de la ligne `y`.
    fn span(&mut self, y: u32, x0: usize, x1: usize) -> &mut [Color] {
        let row = (y % BAND_ROWS * self.width) as usize;
        &mut self.bands[(y / BAND_ROWS) as usize][row + x0..row + x1]
    }

    /// Peint sur la ligne `y` ce que `row` couvre de `first` à `last`, et le vide.
    fn blend_row(&mut self, y: u32, first: usize, last: usize, color: Color) {
        self.touch([first as u32, y, last as u32, y + 1]);
        let mut row = std::mem::take(&mut self.row);
        hadron_raster::blend::blend_covers(self.span(y, first, last), color, &row[first..last]);
        row[first..last].fill(0.0);
        self.row = row;
    }

    /// Remplit le polygone `poly` (pixels DS, 16 coins au plus), les bords lissés : chaque ligne
    /// de la feuille est coupée en 4 sous-lignes ; sur chacune, la forme va d'une entrée à la
    /// sortie suivante (calculées sur ses côtés ; un creux en fait plusieurs), et chaque pixel
    /// reçoit la longueur qu'elle y couvre. La couverture est exacte en largeur, échantillonnée
    /// en hauteur.
    ///
    /// Image : on passe un rouleau de peinture sur chaque quart de ligne, du bord gauche de la
    /// forme à son bord droit ; un pixel à moitié sous le rouleau reçoit une demi-couche.
    pub(crate) fn fill(&mut self, poly: &[(f32, f32)], paint: &Paint) {
        let s = self.scale;
        let (z, (ax, ay)) = (self.zoom, self.anchor);
        let mut buf = [(0.0f32, 0.0f32); 16];
        for (b, &(x, y)) in buf.iter_mut().zip(poly) {
            *b = ((ax + (x - ax) * z) * s, (ay + (y - ay) * z + self.dy) * s);
        }
        let pts = &buf[..poly.len().min(16)];
        let (y0, y1) = pts
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let ys = (y0.floor().max(0.0) as u32)..(y1.ceil().min(self.height as f32) as u32);
        let width = self.width as f32;
        if self.looking {
            let (x0, x1) =
                (pts.iter()).fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
            let (x0, x1) = (
                x0.floor().clamp(0.0, width) as u32,
                x1.ceil().clamp(0.0, width) as u32,
            );
            let print = || paint.print(print_floats(5, pts.iter().flat_map(|p| [p.0, p.1])));
            self.note([x0, ys.start, x1, ys.end], print);
            return;
        }
        for py in ys {
            if !self.wants(py) {
                continue;
            }
            let (mut first, mut last) = (usize::MAX, 0usize);
            for sub in 0..4 {
                let yc = py as f32 + (sub as f32 + 0.5) / 4.0;
                let (mut cuts, mut count) = ([0.0f32; 16], 0);
                for (k, &(ax, ay)) in pts.iter().enumerate() {
                    let (bx, by) = pts[(k + 1) % pts.len()];
                    if (ay <= yc && yc < by) || (by <= yc && yc < ay) {
                        cuts[count] = ax + (yc - ay) * (bx - ax) / (by - ay);
                        count += 1;
                    }
                }
                cuts[..count].sort_unstable_by(f32::total_cmp);
                for pair in cuts[..count].as_chunks::<2>().0 {
                    let (xl, xr) = (pair[0].max(0.0), pair[1].min(width));
                    if xl >= xr {
                        continue;
                    }
                    let (a, b) = (
                        xl.floor() as usize,
                        (xr.ceil() as usize).min(self.width as usize),
                    );
                    for px in [a, b - 1].into_iter().take(if b - a > 1 { 2 } else { 1 }) {
                        let over = xr.min(px as f32 + 1.0) - xl.max(px as f32);
                        self.row[px] += over.max(0.0) / 4.0;
                    }
                    if b - a > 2 {
                        self.steps[a + 1] += 0.25;
                        self.steps[b - 1] -= 0.25;
                    }
                    (first, last) = (first.min(a), last.max(b));
                }
            }
            if first >= last {
                continue;
            }
            // Le dégradé se lit à la hauteur d'avant la réduction.
            let color = paint.at(ay + ((py as f32 + 0.5) / s - self.dy - ay) / z);
            let mut inside = 0.0;
            for px in first..last {
                inside += std::mem::take(&mut self.steps[px]);
                self.row[px] += inside;
            }
            self.blend_row(py, first, last, color);
        }
    }

    /// Un rectangle aux bords droits (les grands fonds) : la part exacte de chaque pixel se lit sur
    /// sa colonne et sa ligne, sans chercher les côtés de la forme.
    pub(crate) fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, paint: &Paint) {
        let (s, z, (ax, ay)) = (self.scale, self.zoom, self.anchor);
        let at_y = |y: f32| (ay + (y - ay) * z + self.dy) * s;
        let (sheet_w, sheet_h) = (self.width as f32, self.height as f32);
        let x0 = ((ax + (x - ax) * z) * s).clamp(0.0, sheet_w);
        let x1 = ((ax + (x + w - ax) * z) * s).clamp(0.0, sheet_w);
        let (y0, y1) = (at_y(y).clamp(0.0, sheet_h), at_y(y + h).clamp(0.0, sheet_h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (a, b) = (x0.floor() as u32, x1.ceil() as u32);
        let (c, d) = (y0.floor() as u32, y1.ceil() as u32);
        if self.note([a, c, b, d], || {
            paint.print(print_floats(6, [x0, y0, x1, y1]))
        }) {
            return;
        }
        self.touch([a, c, b, d]);
        for py in c..d {
            if !self.wants(py) {
                continue;
            }
            let row = y1.min(py as f32 + 1.0) - y0.max(py as f32);
            // Le dégradé se lit à la hauteur d'avant la réduction.
            let color = paint.at(ay + ((py as f32 + 0.5) / s - self.dy - ay) / z);
            // Les deux bouts à part, l'intérieur d'un coup.
            for px in [a, b - 1].into_iter().take(if b - a > 1 { 2 } else { 1 }) {
                let cover = row * (x1.min(px as f32 + 1.0) - x0.max(px as f32));
                self.blend(px, py, color, cover);
            }
            if b - a > 2 {
                let inner = [color[0], color[1], color[2], color[3] * row];
                let span = self.span(py, a as usize + 1, b as usize - 1);
                hadron_raster::blend::blend_span(span, inner);
            }
        }
    }

    /// Un rectangle `[x, y, w, h]` (pixels DS) dont la couleur change de gauche à droite
    /// (`color` : de 0 à 1) : une couleur par colonne de la feuille, d'un bord de pixel à l'autre.
    pub(crate) fn across(&mut self, [x, y, w, h]: [f32; 4], color: impl Fn(f32) -> Color) {
        let s = self.scale;
        let x0 = (x * s).round().clamp(0.0, self.width as f32) as u32;
        let x1 = ((x + w) * s).round().clamp(0.0, self.width as f32) as u32;
        let (top, bottom) = ((y + self.dy) * s, (y + self.dy + h) * s);
        let y0 = top.floor().clamp(0.0, self.height as f32) as u32;
        let y1 = bottom.ceil().clamp(0.0, self.height as f32) as u32;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let colors: Vec<Color> = (x0..x1)
            .map(|px| color((px - x0) as f32 / (x1 - x0) as f32))
            .collect();
        let print = || {
            print_floats(
                print_floats(7, [top, bottom]),
                colors.iter().copied().flatten(),
            )
        };
        if self.note([x0, y0, x1, y1], print) {
            return;
        }
        self.touch([x0, y0, x1, y1]);
        for py in y0..y1 {
            if !self.wants(py) {
                continue;
            }
            let cover = bottom.min(py as f32 + 1.0) - top.max(py as f32);
            for (px, &c) in (x0..x1).zip(&colors) {
                self.blend(px, py, c, cover);
            }
        }
    }

    /// Le contour fermé de `poly`, de largeur `width` (pixels DS) : un rectangle par côté,
    /// prolongé d'une demi-largeur à chaque bout (les coins pleins).
    pub(crate) fn stroke(&mut self, poly: &[(f32, f32)], width: f32, color: Color) {
        let hw = width / 2.0;
        for (k, &(ax, ay)) in poly.iter().enumerate() {
            let (bx, by) = poly[(k + 1) % poly.len()];
            let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            if len == 0.0 {
                continue;
            }
            let (ux, uy) = ((bx - ax) / len * hw, (by - ay) / len * hw);
            let (nx, ny) = (-uy, ux);
            self.fill(
                &[
                    (ax - ux + nx, ay - uy + ny),
                    (bx + ux + nx, by + uy + ny),
                    (bx + ux - nx, by + uy - ny),
                    (ax - ux - nx, ay - uy - ny),
                ],
                &Paint::Solid(color),
            );
        }
    }

    /// Le halo doré de la surbrillance : quatre contours de plus en plus larges et pâles.
    pub(crate) fn glow(&mut self, poly: &[(f32, f32)], pulse: f32) {
        let glow = [1.0, (200.0 + 40.0 * pulse) / 255.0, 80.0 / 255.0, 1.0];
        let reach = 2.5 + 3.5 * pulse;
        for k in (1..=4).rev() {
            let k = k as f32;
            self.stroke(
                poly,
                1.2 + 2.0 * reach * k / 4.0,
                alpha(glow, 0.2 * (1.0 - (k - 1.0) / 4.0)),
            );
        }
    }

    /// Un texte dans la police du jeu (chaque pixel de la police, un carré d'un pixel DS), cerné
    /// de `outline` s'il y en a. Toute la ligne est d'abord rangée dans une grille (un pochoir),
    /// puis chaque couche (le contour, l'ombre, l'encre) est peinte **en une seule fois** :
    /// peindre carré par carré laisserait une couture entre deux voisins à cheval sur un pixel de
    /// la feuille (deux demi-couches ne font pas une couche pleine).
    pub(crate) fn text(
        &mut self,
        font: &Font,
        s: &str,
        x: f32,
        y: f32,
        ink: Color,
        outline: Option<Color>,
    ) {
        // La grille de la ligne, avec un pixel de marge autour pour le contour.
        let width = text_width(font, s) as usize + usize::from(font.cell_width) + 2;
        let height = usize::from(font.cell_height) + 2;
        let mut grid = vec![0u8; width * height];
        let mut pen = 1i32;
        for ch in s.chars() {
            let index = font.index(font_code(ch));
            let w = font.width(index);
            for gy in 0..u32::from(font.cell_height) {
                for gx in 0..u32::from(font.cell_width) {
                    let v = font.pixel(index, gx, gy);
                    let at = pen + i32::from(w.left) + gx as i32;
                    if v != 0 && (0..width as i32).contains(&at) {
                        grid[(gy as usize + 1) * width + at as usize] = v;
                    }
                }
            }
            pen += (i32::from(w.left) + i32::from(w.glyph) + 1).max(0);
        }
        let origin = (x - 1.0, y - 1.0);
        if let Some(o) = outline {
            let mut around = vec![false; grid.len()];
            for (i, _) in grid.iter().enumerate().filter(|(_, v)| **v == 1) {
                // L'encre elle-même, ses quatre voisins, et l'ombre en bas à droite (la marge
                // garde tous ces indices dans la grille, sauf au bout du tableau).
                for j in [i, i - 1, i + 1, i - width, i + width, i + width + 1] {
                    if let Some(cell) = around.get_mut(j) {
                        *cell = true;
                    }
                }
            }
            self.stencil(&around, width, origin, o);
        }
        let shade = [ink[0] / 3.0, ink[1] / 3.0, ink[2] / 3.0, ink[3]];
        for (color, main) in [(shade, false), (ink, true)] {
            let layer: Vec<bool> = grid.iter().map(|&v| v != 0 && (v == 1) == main).collect();
            if layer.contains(&true) {
                self.stencil(&layer, width, origin, color);
            }
        }
    }

    /// Peint d'un coup les cases pleines de `grid` (`width` cases par ligne, chacune d'un pixel
    /// DS, la première en `(x0, y0)`) : chaque pixel de la feuille reçoit la part exacte que les
    /// cases pleines en couvrent, additionnée avant de peindre.
    fn stencil(&mut self, grid: &[bool], width: usize, (x0, y0): (f32, f32), color: Color) {
        let (s, z, (ax, ay)) = (self.scale, self.zoom, self.anchor);
        let cell = z * s;
        let (mut left, mut top) = ((ax + (x0 - ax) * z) * s, (ay + (y0 - ay) * z + self.dy) * s);
        // Des cases de pixels entiers : calées sur ceux de la feuille (des bords nets).
        if (cell - cell.round()).abs() < 1e-3 {
            (left, top) = (left.round(), top.round());
        }
        let height = grid.len() / width;
        let bottom = top + height as f32 * cell;
        let sheet = self.width as f32;
        let ys =
            (top.floor().max(0.0) as u32)..(bottom.ceil().clamp(0.0, self.height as f32) as u32);
        if self.looking {
            let right = (left + width as f32 * cell).ceil().clamp(0.0, sheet) as u32;
            let print = || {
                let h = print_floats(8, [left, top, cell].into_iter().chain(color));
                (grid.chunks(64)).fold(mix(h, width as u64, grid.len() as u64), |h, cells| {
                    let bits = cells.iter().fold(0u64, |b, &c| b << 1 | u64::from(c));
                    mix(h, bits, 9)
                })
            };
            self.note([left.max(0.0) as u32, ys.start, right, ys.end], print);
            return;
        }
        for py in ys {
            if !self.wants(py) {
                continue;
            }
            let (y, mut first, mut last) = (py as f32, usize::MAX, 0usize);
            let rows = (((y - top) / cell).floor().max(0.0) as usize)
                ..(((y + 1.0 - top) / cell).ceil().max(0.0) as usize).min(height);
            for gy in rows {
                let at = top + gy as f32 * cell;
                let over_y = ((at + cell).min(y + 1.0) - at.max(y)).max(0.0);
                let row = &grid[gy * width..(gy + 1) * width];
                let mut gx = 0;
                while gx < width {
                    if !row[gx] {
                        gx += 1;
                        continue;
                    }
                    // Une suite de cases pleines, d'un bord à l'autre.
                    let start = gx;
                    while gx < width && row[gx] {
                        gx += 1;
                    }
                    let xl = (left + start as f32 * cell).max(0.0);
                    let xr = (left + gx as f32 * cell).min(sheet);
                    if xl >= xr {
                        continue;
                    }
                    let (a, b) = (xl.floor() as usize, xr.ceil() as usize);
                    for px in a..b {
                        let over = xr.min(px as f32 + 1.0) - xl.max(px as f32);
                        self.row[px] += over.max(0.0) * over_y;
                    }
                    (first, last) = (first.min(a), last.max(b));
                }
            }
            if first >= last {
                continue;
            }
            self.blend_row(py, first, last, color);
        }
    }

    /// Comme [`Self::text`], réduit à l'échelle `k` autour de (x, y) (les petites étiquettes du
    /// HUD du Garage) : la police reste celle du jeu, ses carrés rapetissent et se lissent.
    pub(crate) fn text_scaled(
        &mut self,
        font: &Font,
        s: &str,
        (x, y, k): (f32, f32, f32),
        ink: Color,
        outline: Option<Color>,
    ) {
        let kept = (self.zoom, self.anchor);
        (self.zoom, self.anchor) = (kept.0 * k, (x, y));
        self.text(font, s, x, y, ink, outline);
        (self.zoom, self.anchor) = kept;
    }

    /// L'image `rgba` (`width` pixels de large, opacité non prémultipliée), son rectangle
    /// `[x, y, w, h]` posé sur le rectangle `dst` (pixels DS), nette à toute échelle : deux pixels
    /// voisins ne se mêlent que sur un pixel de la feuille, à leur frontière (des carrés aux bords
    /// francs, comme la police) ; rapetissée, elle est lissée.
    pub(crate) fn image(&mut self, rgba: &[u8], width: usize, src: [u32; 4], dst: [f32; 4]) {
        let s = self.scale;
        let [sx, sy, sw, sh] = src.map(|v| v as f32);
        let [dx, dy, dw, dh] = dst;
        let (x0, y0) = (
            (dx * s).floor().max(0.0) as u32,
            ((dy + self.dy) * s).floor().max(0.0) as u32,
        );
        let x1 = ((dx + dw) * s).ceil().min(self.width as f32) as u32;
        let y1 = (((dy + self.dy) + dh) * s).ceil().min(self.height as f32) as u32;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let print = || {
            let h = print_bytes(10, rgba);
            print_floats(mix(h, width as u64, 10), [sx, sy, sw, sh, dx, dy, dw, dh])
        };
        if self.note([x0, y0, x1, y1], print) {
            return;
        }
        self.touch([x0, y0, x1, y1]);
        // La taille d'un pixel de l'image sur la feuille resserre le mélange.
        let size = ((s * dw / sw).max(1.0), (s * dh / sh).max(1.0));
        for py in y0..y1 {
            if !self.wants(py) {
                continue;
            }
            for px in x0..x1 {
                // Le centre du pixel de la feuille, dans l'image.
                let u = sx + ((px as f32 + 0.5) / s - dx) / dw * sw - 0.5;
                let v = sy + ((py as f32 + 0.5) / s - self.dy - dy) / dh * sh - 0.5;
                if u < sx - 0.5 || v < sy - 0.5 || u > sx + sw - 0.5 || v > sy + sh - 0.5 {
                    continue;
                }
                let [r, g, b, a] = texel_at(rgba, width, (u, v), size);
                if a > 0.0 {
                    self.blend(px, py, [r, g, b, 1.0], a);
                }
            }
        }
    }

    /// L'image `sheet`, déjà à la finesse de la feuille, posée pixel pour pixel sur `dst` à
    /// l'opacité `a`, ses couleurs assombries de `shade` (1 : telles quelles) ; faux (rien de
    /// peint) si elle n'a pas cette taille.
    pub(crate) fn blit(&mut self, sheet: &HudSheet, dst: [f32; 4], a: f32, shade: f32) -> bool {
        let [x, y, w, h] = dst.map(|v| (v * self.scale).round() as i64);
        if (w, h) != (sheet.width as i64, sheet.height as i64) {
            return false;
        }
        let (x0, x1) = (x.max(0), (x + w).min(i64::from(self.width)));
        let (y0, y1) = (y.max(0), (y + h).min(i64::from(self.height)));
        if x0 >= x1 || y0 >= y1 {
            return true;
        }
        let area = [x0 as u32, y0 as u32, x1 as u32, y1 as u32];
        let print = || {
            let h = print_floats(print_bytes(11, &sheet.rgba), [a, shade]);
            mix(h, x as u64, y as u64)
        };
        if self.note(area, print) {
            return true;
        }
        self.touch(area);
        let pixels = sheet.rgba.as_chunks::<4>().0;
        for py in y0..y1 {
            if !self.wants(py as u32) {
                continue;
            }
            let row = &pixels[((py - y) * w + x0 - x) as usize..][..(x1 - x0) as usize];
            let under = self.span(py as u32, x0 as usize, x1 as usize);
            for (d, p) in under.iter_mut().zip(row).filter(|(_, p)| p[3] > 0) {
                let k = f32::from(p[3]) / 255.0 * a;
                for i in 0..3 {
                    d[i] = f32::from(p[i]) / 255.0 * shade * k + d[i] * (1.0 - k);
                }
                d[3] = k + d[3] * (1.0 - k);
            }
        }
        true
    }

    /// L'image `rgba` (`width` pixels de large) posée sur `dst` (pixels DS) à l'opacité `a`, chaque
    /// pixel net : un carré de la feuille.
    pub(crate) fn pixels(&mut self, rgba: &[u8], width: usize, dst: [f32; 4], a: f32) {
        let s = self.scale;
        let height = rgba.len() / 4 / width.max(1);
        let [dx, dy, dw, dh] = dst;
        let dy = dy + self.dy;
        let x0 = (dx * s).round().max(0.0) as u32;
        let y0 = (dy * s).round().max(0.0) as u32;
        let x1 = ((dx + dw) * s).round().clamp(0.0, self.width as f32) as u32;
        let y1 = ((dy + dh) * s).round().clamp(0.0, self.height as f32) as u32;
        if x0 >= x1 || y0 >= y1 || height == 0 {
            return;
        }
        let print = || {
            let h = mix(print_bytes(12, rgba), width as u64, 12);
            print_floats(h, [dx, dy, dw, dh, a])
        };
        if self.note([x0, y0, x1, y1], print) {
            return;
        }
        self.touch([x0, y0, x1, y1]);
        for py in y0..y1 {
            if !self.wants(py) {
                continue;
            }
            let v = ((py as f32 + 0.5) / s - dy) / dh * height as f32;
            for px in x0..x1 {
                let u = ((px as f32 + 0.5) / s - dx) / dw * width as f32;
                let (u, v) = ((u as usize).min(width - 1), (v as usize).min(height - 1));
                let p = &rgba[4 * (v * width + u)..][..4];
                let k = f32::from(p[3]) / 255.0 * a;
                if k > 0.0 {
                    let c = [0, 1, 2].map(|i| f32::from(p[i]) / 255.0);
                    self.blend(px, py, [c[0], c[1], c[2], 1.0], k);
                }
            }
        }
    }

    /// Ne garde de ce qui est peint que la part `seen` (0 à 1) de chaque point (x, y) de l'image
    /// (pixels DS) : ce qui passe derrière un décor.
    pub(crate) fn veil(&mut self, seen: impl Fn(u32, u32) -> f32) {
        let Some([x0, y0, x1, y1]) = self.painted else {
            return;
        };
        let s = self.scale as u32;
        if self.looking {
            for y in (y0..y1).step_by(BAND_ROWS as usize) {
                let end = (y / BAND_ROWS * BAND_ROWS + BAND_ROWS).min(y1);
                let shares = (y / s..end.div_ceil(s))
                    .flat_map(|y| (x0 / s..x1.div_ceil(s)).map(move |x| (x, y)))
                    .map(|(x, y)| seen(x, y));
                let print = print_floats(13, shares);
                self.note([x0, y, x1, end], || print);
            }
            return;
        }
        for y in y0..y1 {
            if !self.wants(y) {
                continue;
            }
            for x in x0..x1 {
                let k = seen(x / s, y / s);
                if k < 1.0 {
                    let px = &mut self.span(y, x as usize, x as usize + 1)[0];
                    *px = px.map(|c| c * k);
                }
            }
        }
    }

    /// Un pictogramme centré en `(cx, cy)`, agrandi de `zoom`.
    /// Les étiquettes P1/P2 réduites de `size` autour de leurs pieds, à leur place dans l'image
    /// 4:3 du milieu de la feuille ; chaque pixel calé sur ceux de la feuille (net), suivant la
    /// luminosité de l'écran.
    /// `below` : ce que le coin en haut à droite laisse à un autre (le compteur d'images).
    fn labels(&mut self, labels: &[LabelImage], size: f32, below: f32) {
        let s = self.scale;
        // L'image 4:3 au milieu de la feuille.
        let off = (self.ds_width - 256.0) / 2.0;
        for label in labels {
            let (mut left, mut top) = (label.left as f32 + off, label.top as f32);
            let (mut ax, mut ay) = (label.anchor.0 as f32 + off, label.anchor.1 as f32);
            let mut size = size;
            match label.place {
                Place::Robo => {}
                // Son coin en haut à droite posé près de celui de l'image, et réduit autour de lui.
                Place::StartBack => {
                    (ax, ay) = (self.ds_width - START_BACK_MARGIN, START_BACK_MARGIN + below);
                    (left, top) = (ax - label.w as f32, ay);
                    size = START_BACK_SIZE;
                }
                Place::Clock => {
                    (left, top) = (left + off, top + below);
                    size = 1.0;
                }
            }
            let at = |v: f32, a: f32| a + (v - a) * size;
            for (i, c) in label.px.iter().enumerate() {
                let Some(c) = c else { continue };
                let (x, y) = (left + (i % label.w) as f32, top + (i / label.w) as f32);
                let edge = |v: f32| (v * s).round() as i64;
                let (xa, xb) = (edge(at(x, ax)), edge(at(x + 1.0, ax)));
                let (ya, yb) = (edge(at(y, ay) + self.dy), edge(at(y + 1.0, ay) + self.dy));
                let (xa, xb) = (xa.max(0), xb.min(i64::from(self.width)));
                let (ya, yb) = (ya.max(0), yb.min(i64::from(self.height)));
                if xa >= xb || ya >= yb {
                    continue;
                }
                let color = faded(
                    [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.0),
                    label.bright,
                );
                let area = [xa as u32, ya as u32, xb as u32, yb as u32];
                if self.note(area, || print_floats(14, color)) {
                    continue;
                }
                self.touch(area);
                for py in ya..yb {
                    if !self.wants(py as u32) {
                        continue;
                    }
                    for px in xa..xb {
                        self.blend(px as u32, py as u32, color, 1.0);
                    }
                }
            }
        }
    }

    /// Ses pixels agrandis « au plus proche » : chacun couvre des pixels entiers de la feuille
    /// (des bords lissés laisseraient une grille entre eux).
    fn icon(&mut self, icon: &Icon, cx: f32, cy: f32, outlined: bool, zoom: f32) {
        // La réduction du HUD : le centre rapproché de l'ancre, le pictogramme plus petit.
        let (ax, ay) = self.anchor;
        let (cx, cy) = (ax + (cx - ax) * self.zoom, ay + (cy - ay) * self.zoom);
        let zoom = zoom * self.zoom;
        let x0 = (cx - icon.w as f32 * zoom / 2.0).round();
        let y0 = (cy - icon.h as f32 * zoom / 2.0).round();
        let pixels = if outlined {
            &icon.outlined
        } else {
            &icon.plain
        };
        let s = self.scale;
        // Le bord d'un pixel du pictogramme, en pixels de la feuille.
        let edge =
            |start: f32, k: usize, dy: f32| ((start + k as f32 * zoom + dy) * s).round() as i64;
        for (i, c) in pixels.iter().enumerate() {
            let Some(c) = c else { continue };
            let (x, y) = (i % icon.w, i / icon.w);
            let (xa, xb) = (edge(x0, x, 0.0), edge(x0, x + 1, 0.0));
            let (ya, yb) = (edge(y0, y, self.dy), edge(y0, y + 1, self.dy));
            let (xa, xb) = (xa.max(0), xb.min(i64::from(self.width)));
            let (ya, yb) = (ya.max(0), yb.min(i64::from(self.height)));
            if xa >= xb || ya >= yb {
                continue;
            }
            let area = [xa as u32, ya as u32, xb as u32, yb as u32];
            if self.note(area, || print_floats(15, *c)) {
                continue;
            }
            self.touch(area);
            for py in ya..yb {
                if !self.wants(py as u32) {
                    continue;
                }
                for px in xa..xb {
                    self.blend(px as u32, py as u32, *c, 1.0);
                }
            }
        }
    }
}

/// La couleur `c` sous la luminosité de l'écran `bright` (`MASTER_BRIGHT` : facteur bits 0 à 4,
/// borné à 16 ; sens bits 14 et 15, 1 vers le blanc, 2 vers le noir), comme l'assemblage.
fn faded(c: [f32; 3], bright: u16) -> Color {
    let evy = f32::from((bright & 0x1F).min(16)) / 16.0;
    let c = match bright >> 14 {
        1 => c.map(|v| v + (1.0 - v) * evy),
        2 => c.map(|v| v - v * evy),
        _ => c,
    };
    [c[0], c[1], c[2], 1.0]
}

/// Un parallélogramme penché : le haut décalé de `k` vers la droite.
fn slant(x: f32, y: f32, w: f32, h: f32, k: f32) -> [(f32, f32); 4] {
    [(x + k, y), (x + w, y), (x + w - k, y + h), (x, y + h)]
}

/// Un hexagone pointe en haut, de rayon `r`.
fn hexagon(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..6)
        .map(|k| {
            let a = std::f32::consts::PI / 6.0 + k as f32 * std::f32::consts::PI / 3.0;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Comment dessiner : l'opacité des fonds (0 à 1), la pulsation de la Fusion pleine (0 à 1),
/// la taille des dispositions 3 et 6 (1 : celle des maquettes).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub opacity: f32,
    pub pulse: f32,
    pub size: f32,
    /// L'horloge du HUD, en secondes (le halo de la lame pleine).
    pub clock: f32,
    /// La langue de nos mots.
    pub language: crate::enhancements::Language,
}

impl Look {
    /// Celui des réglages au tour n° `tour` (qui fait battre la pulsation).
    fn of(settings: &crate::enhancements::Enhancements, tour: u64) -> Self {
        let pulse = 0.5 + 0.5 * (std::f64::consts::TAU * tour as f64 / PULSE_TOURS).sin() as f32;
        Self {
            opacity: f32::from(settings.hud_opacity.min(100)) / 100.0,
            pulse,
            size: f32::from(settings.hud_size.clamp(10, 100)) / 100.0,
            clock: tour as f32 / 30.0,
            language: crate::menu_text::menu_language(settings),
        }
    }
}

/// Le HUD d'un tour sur une feuille neuve.
struct Painter<'a> {
    cv: &'a mut Canvas,
    art: &'a HudArt,
    v: &'a HudValues,
    look: Look,
}

impl Painter<'_> {
    fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, bar: Bar, k: f32) {
        let color = self.art.bars[usize::from(bar.waiting)];
        let high = std::array::from_fn(|i| if i == 3 { 1.0 } else { (color[i] + 1.0) / 2.0 });
        self.cv.fill(&slant(x, y, w, h, k), &Paint::Solid(TRACK));
        let wf = w * bar.fill;
        if wf > 0.0 {
            self.cv
                .fill(&slant(x, y, wf, h, k.min(wf)), &Paint::Solid(color));
        }
        self.cv.rect(
            x + k,
            y,
            (wf - k).max(0.0),
            (h / 3.0).min(1.0),
            &Paint::Solid(high),
        );
    }

    /// Les pods en hexagones côte à côte (allumés ceux qui restent à lancer).
    fn pods(&mut self, x: f32, y: f32, r: f32) {
        let (max, left) = self.v.pods;
        let green = self.art.bars[0];
        for i in 0..max {
            let hex = hexagon(x + i as f32 * (2.0 * r + 2.0), y, r);
            self.cv
                .fill(&hex, &Paint::Solid(if i < left { green } else { TRACK }));
            self.cv.stroke(&hex, 1.0, DARK);
        }
    }

    fn speed(&mut self, x: f32, y: f32, right: bool, outline: Option<Color>) {
        let s = format!("{:03} hm/s", self.v.speed.clamp(0, 999));
        let w = text_width(&self.art.font, &s);
        let x = if right { x - w } else { x };
        self.cv.text(&self.art.font, &s, x, y, INK, outline);
    }

    /// 3 : le décagone, côté plat en haut, en 10 triangles allumés dans le sens des aiguilles
    /// d'une montre depuis le côté du haut, aux couleurs de la jauge du jeu, cerné du métal de son
    /// socle ; pleine, les contours blanchissent en pulsant, comme la lame
    /// ([`crate::map_hud::soul_blade`]).
    fn fusion_decagon(&mut self, cx: f32, cy: f32, r: f32, f: FusionGauge) {
        use crate::map_hud::{metal_line, soul_colors, soul_edge};
        use std::f32::consts::PI;
        let at = |i: usize, r: f32| {
            let a = -PI / 2.0 - PI / 10.0 + i as f32 * PI / 5.0;
            (cx + r * a.cos(), cy + r * a.sin())
        };
        let edge = soul_edge(f.live && f.full, self.look.pulse, 1.0);
        let ring: Vec<(f32, f32)> = (0..10).map(|i| at(i, r + 1.6)).collect();
        metal_line(
            self.cv,
            &ring,
            true,
            [cy - r - 2.5, cy + r + 2.5],
            (f.live, edge, 1.0),
        );
        let (off, on) = (
            soul_colors(false, f.live, 1.0),
            soul_colors(true, f.live, 1.0),
        );
        for i in 0..10 {
            let tri = [(cx, cy), at(i, r), at(i + 1, r)];
            let lit = f.live && (f.full || (i as f32 + 0.5) / 10.0 <= f.fill);
            let paint = Paint::Grad(cy - r, cy + r, if lit { &on } else { &off });
            self.cv.fill(&tri, &paint);
            self.cv.stroke(&tri, 0.5, edge);
        }
    }

    /// Une plaque en biais translucide, cernée de cyan.
    fn plate(&mut self, x: f32, y: f32, w: f32, h: f32, k: f32) {
        let shape = slant(x, y, w, h, k);
        self.cv
            .fill(&shape, &Paint::Solid(alpha(NAVY, self.look.opacity)));
        self.cv.stroke(&shape, 1.0, CYAN);
    }

    /// 4 : la bande (fond en dégradé, liseré cyan), les armes, la Fusion en lame, la
    /// vitesse ; dessinée sous l'image (`dy` = 0) ou posée sur son bas (`dy` = −22). En survie, la
    /// série : à la place des armes si elles sont cachées, sinon entre la lame et la vitesse.
    fn band(&mut self, items: HudItems) {
        let a = self.look.opacity;
        let stops = [
            (0.0, alpha(rgb(0x0d1b2e), a)),
            (1.0, alpha(rgb(0x04080f), a)),
        ];
        let w = self.cv.ds_width;
        // (Posée sur l'arène, la bande est plus étroite : la lame laisse sa place à la série.)
        let tight = self.v.survive.is_some() && items.speed && w < 360.0;
        // Les armes et la vitesse cachées : la lame s'allonge jusqu'au bord droit.
        let (blade_at, blade) = match (items.speed, tight) {
            (false, _) => (w - 122.0, 114.0),
            (true, true) => (BLADE_AT, 36.0),
            (true, false) => (BLADE_AT, 62.0),
        };
        self.cv.rect(
            0.0,
            H,
            w,
            BAND as f32,
            &Paint::Grad(H, H + BAND as f32, &stops),
        );
        self.cv.rect(0.0, H, w, 1.0, &Paint::Solid(CYAN_DIM));
        for (k, x) in [4.0, 72.0, 140.0].into_iter().enumerate() {
            if !items.get(Item::ALL[k]) {
                continue;
            }
            self.cv
                .icon(&self.art.icons[k], x + 10.0, H + 11.0, true, 1.0);
            match k {
                0 => self.bar(x + 23.0, H + 8.0, 40.0, 6.0, self.v.gun, 3.0),
                1 => self.bar(x + 23.0, H + 8.0, 40.0, 6.0, self.v.bomb, 3.0),
                _ => self.pods(x + 28.0, H + 11.0, 4.5),
            }
        }
        if let Some(f) = self.v.fusion {
            // La lame des autres écrans (choix du développeur, 2026-12-16) ; la colonne et les plaques
            // gardent leur propre jauge.
            let level = if f.full { 1.0 } else { f.fill };
            let at = [blade_at, H + 8.0, blade, 6.0];
            crate::map_hud::soul_blade(self.cv, at, level, f.live, self.look.clock, 1.0);
        }
        if items.speed {
            self.speed(w - 4.0, H + 5.0, true, None);
        }
        if let Some(score) = self.v.survive {
            let [count, cash] = score.texts(self.look.language);
            if items.speed {
                let x = blade_at + blade + 4.0;
                self.small(&count, (x, H + 4.0, 0.5), INK);
                self.small(&cash, (x, H + 12.0, 0.5), GOLD);
            } else {
                self.small(&count, (8.0, H + 5.0, 1.0), INK);
                let x = 8.0 + text_width(&self.art.font, &count) + 12.0;
                self.small(&cash, (x, H + 5.0, 1.0), GOLD);
            }
        }
    }

    /// Un texte à l'échelle `k`, cerné de sombre.
    fn small(&mut self, s: &str, at: (f32, f32, f32), ink: Color) {
        self.cv.text_scaled(&self.art.font, s, at, ink, Some(DARK));
    }

    /// Les touches du rêve, sur une ligne au bas de l'image (maquette R2), sur une plaque aux
    /// couleurs du panneau de la DS : son dégradé bleu, son liseré, ses touches grises en relief.
    fn keys_line(&mut self) {
        if self.v.keys.is_empty() {
            return;
        }
        let font = &self.art.font;
        let cap = |key: &str| (0.5 * text_width(font, key) + 5.0).max(9.0);
        let (k, wide) = keys_fit(&self.v.keys, font);
        let (mut x, y) = ((W - wide) / 2.0, H - 16.0);
        let (top, deep) = (y - 4.5, 18.0);
        let plate = crate::garage_hud::cut(x - 8.0, top, wide + 16.0, deep, 4.0);
        // (Assez opaque pour se lire sur la lave, quel que soit le réglage.)
        let stops = PANEL.map(|(at, c)| (at, alpha(c, self.look.opacity.max(0.9))));
        (self.cv).fill(&plate, &Paint::Grad(top, top + deep, &stops));
        (self.cv).stroke(&plate, 0.8, PANEL_EDGE);
        for (key, action) in &self.v.keys {
            let w = cap(key);
            // L'ombre, la touche et son reflet.
            let shape = |d: f32| crate::garage_hud::cut(x + d, y + d, w, 9.0, 2.0);
            self.cv.fill(&shape(0.8), &Paint::Solid(alpha(DARK, 0.7)));
            (self.cv).fill(&shape(0.0), &Paint::Grad(y, y + 9.0, &CAP));
            self.cv.stroke(&shape(0.0), 0.5, CAP_EDGE);
            let at = (x + (w - 0.5 * (text_width(font, key) - 1.0)) / 2.0, y + 1.5);
            (self.cv).text_scaled(font, key, (at.0, at.1, 0.5), INK, Some(CAP_INK));
            x += w + 3.0;
            let drop = if k < 0.75 { 1.5 } else { 0.0 };
            (self.cv).text_scaled(font, action, (x, y + drop, k), INK, Some(DARK));
            x += k * text_width(font, action) + KEYS_GAP;
        }
    }

    /// « Touch to Start!! » d'une démo, au milieu, au-dessus du HUD, à la moitié de sa taille (il
    /// tient tout l'écran du bas de la DS).
    fn start_icon(&mut self) {
        if self.v.to_start {
            let art = &self.art.to_start;
            let rgba: Vec<u8> = art.pixels.iter().flatten().copied().collect();
            let (w, h) = (0.5 * art.width as f32, 0.5 * art.height as f32);
            let at = [((W - w) / 2.0).round(), H - 34.0 - h, w, h];
            self.cv.pixels(&rgba, art.width as usize, at, 1.0);
        }
    }

    /// La série de la survie dans le coin en haut à gauche (colonne et plaques ; choix du
    /// développeur, 2026-12-16).
    fn survive_plate(&mut self) {
        let Some(score) = self.v.survive else { return };
        (self.cv.zoom, self.cv.anchor) = (self.look.size, (0.0, 0.0));
        let texts = score.texts(self.look.language);
        let wide = (texts.iter().map(|s| 0.75 * text_width(&self.art.font, s))).fold(0.0, f32::max);
        self.plate(4.0, 4.0, wide + 21.0, SURVIVE_PLATE, 7.0);
        for (n, (s, ink)) in texts.iter().zip([INK, GOLD]).enumerate() {
            self.zoomed(s, (13.0 - 2.0 * n as f32, 7.0 + 10.0 * n as f32, 0.75), ink);
        }
    }

    /// Comme [`Self::small`], sous la réduction du HUD autour de son ancre.
    fn zoomed(&mut self, s: &str, (x, y, k): (f32, f32, f32), ink: Color) {
        let (z, (ax, ay)) = (self.cv.zoom, self.cv.anchor);
        self.small(s, (ax + (x - ax) * z, ay + (y - ay) * z, k), ink);
    }

    /// 3 : la colonne, empilée depuis le haut ([`column_slots`]).
    fn column(&mut self, items: HudItems) {
        // Réduite, la colonne garde son haut et son bord gauche.
        (self.cv.zoom, self.cv.anchor) = (self.look.size, (0.0, 51.0));
        for (item, top) in column_slots(items, self.v.fusion.is_some()) {
            match item {
                Item::Gun | Item::Bomb | Item::Pod => {
                    let k = item as usize;
                    let (cx, cy) = (16.0, top + 15.0);
                    let hex = hexagon(cx, cy, 13.0);
                    self.cv
                        .fill(&hex, &Paint::Solid(alpha(NAVY, self.look.opacity)));
                    self.cv.stroke(&hex, 1.0, CYAN);
                    self.cv.icon(&self.art.icons[k], cx, cy, false, 0.8);
                    let (h, x, y) = (22.0, 32.0, cy - 11.0);
                    let green = self.art.bars[0];
                    if item == Item::Pod {
                        let (max, left) = self.v.pods;
                        for i in 0..max {
                            let c = if i < left { green } else { TRACK };
                            self.cv
                                .rect(x, y + i as f32 * 12.0, 3.0, 10.0, &Paint::Solid(c));
                        }
                    } else {
                        let bar = if item == Item::Gun {
                            self.v.gun
                        } else {
                            self.v.bomb
                        };
                        let color = self.art.bars[usize::from(bar.waiting)];
                        self.cv.rect(x, y, 3.0, h, &Paint::Solid(TRACK));
                        self.cv.rect(
                            x,
                            y + h * (1.0 - bar.fill),
                            3.0,
                            h * bar.fill,
                            &Paint::Solid(color),
                        );
                    }
                }
                Item::Fusion => {
                    if let Some(f) = self.v.fusion {
                        self.fusion_decagon(16.0, top + 15.5, 12.0, f);
                    }
                }
                Item::Speed => self.speed(4.0, top + 4.0, false, Some(DARK)),
            }
        }
    }

    /// 6 : les plaques, serrées vers la gauche ; la vitesse au bord droit ([`plate_slots`]).
    fn plates(&mut self, items: HudItems) {
        let (y, h) = (170.0, 18.0);
        for (item, x) in plate_slots(items, self.v.fusion.is_some()) {
            // Réduites, les plaques gardent le bas ; celles de gauche le bord gauche, la vitesse
            // le bord droit.
            let anchor = if item == Item::Speed {
                (W, y + h)
            } else {
                (0.0, y + h)
            };
            (self.cv.zoom, self.cv.anchor) = (self.look.size, anchor);
            match item {
                Item::Speed => {
                    self.plate(x, y, SPEED_PLATE, h, 6.0);
                    self.speed(x + SPEED_PLATE - 8.0, 173.0, true, None);
                }
                Item::Fusion => {
                    self.plate(x, y, PLATE, h, 6.0);
                    if let Some(f) = self.v.fusion {
                        let level = if f.full { 1.0 } else { f.fill };
                        let at = [x + 10.0, y + 6.0, 42.0, 6.0];
                        crate::map_hud::soul_blade(
                            self.cv,
                            at,
                            level,
                            f.live,
                            self.look.clock,
                            1.0,
                        );
                    }
                }
                _ => {
                    let k = item as usize;
                    self.plate(x, y, PLATE, h, 6.0);
                    // La case du pictogramme, assez large pour le contenir à toutes les hauteurs
                    // malgré son biais (avis du développeur : il dépassait de la case de 16).
                    self.cv.fill(
                        &slant(x + 1.0, y + 1.0, 23.0, h - 2.0, 5.0),
                        &Paint::Solid(alpha(CYAN, 0.25)),
                    );
                    self.cv
                        .icon(&self.art.icons[k], x + 12.5, y + h / 2.0, false, 0.7);
                    match item {
                        Item::Gun => self.bar(x + 28.0, y + 7.0, 26.0, 4.0, self.v.gun, 3.0),
                        Item::Bomb => self.bar(x + 28.0, y + 7.0, 26.0, 4.0, self.v.bomb, 3.0),
                        _ => self.pods(x + 33.0, y + 9.0, 4.0),
                    }
                }
            }
        }
    }
}

impl SurviveScore {
    /// « 7 Defeated » et la récompense, dans la langue du jeu.
    fn texts(self, language: crate::enhancements::Language) -> [String; 2] {
        let word = crate::menu_text::tr(language, "Defeated");
        [format!("{} {word}", self.wins), reward_text(self.cents)]
    }
}

/// Une récompense de la survie (centimes) comme la DS l'écrit : « $10.00 », « ¢10.00 » en Europe (où
/// les autres écrans écrivent « 1 000 ¢ »).
pub(crate) fn reward_text(cents: i32) -> String {
    let dollars = crate::text::money(100).contains('$');
    let sign = if dollars { '$' } else { '¢' };
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

/// La couleur de la récompense (celle de l'argent des autres écrans).
const GOLD: Color = rgb(0xffe27a);
/// Le bord gauche de la lame dans la bande.
const BLADE_AT: f32 = 198.0;
/// La hauteur de la plaque de la survie, et de combien elle fait descendre le compteur des coups
/// (en haut à gauche aussi).
const SURVIVE_PLATE: f32 = 25.0;
pub const COUNTER_DROP: i32 = 24;

/// La largeur d'une plaque d'arme ou de la Fusion, et celle de la vitesse (pixels DS).
const PLATE: f32 = 60.0;
const SPEED_PLATE: f32 = 78.0;

/// Les éléments montrés, dans leur ordre (la Fusion seulement si le combat la montre).
fn shown(items: HudItems, fusion: bool) -> impl Iterator<Item = Item> {
    Item::ALL
        .into_iter()
        .filter(move |&i| items.get(i) && (i != Item::Fusion || fusion))
}

/// 3 : chaque élément montré et le haut de sa case (pixels DS) ; empilés depuis 51, un élément
/// retiré, les suivants remontent (choix du développeur).
pub fn column_slots(items: HudItems, fusion: bool) -> Vec<(Item, f32)> {
    let mut top = 51.0;
    shown(items, fusion)
        .map(|item| {
            let at = top;
            top += match item {
                Item::Fusion => 31.0,
                Item::Speed => 0.0,
                _ => 30.0,
            };
            (item, at)
        })
        .collect()
}

/// 6 : chaque élément montré et le bord gauche de sa plaque ; serrées vers la gauche depuis 4,
/// une tous les 64 pixels ; la vitesse au bord droit (choix du développeur).
pub fn plate_slots(items: HudItems, fusion: bool) -> Vec<(Item, f32)> {
    let mut x = 4.0;
    shown(items, fusion)
        .map(|item| {
            if item == Item::Speed {
                return (item, W - SPEED_PLATE - 4.0);
            }
            let at = x;
            x += 64.0;
            (item, at)
        })
        .collect()
}

/// La ligne des touches du rêve : l'écart entre deux, les couleurs de sa plaque et d'une touche
/// (celles du panneau de la DS, `battle/download.lz`).
const KEYS_GAP: f32 = 9.0;
const PANEL: [(f32, Color); 3] = [
    (0.0, rgb(0x5478a0)),
    (0.45, rgb(0x2a3f6c)),
    (1.0, rgb(0x0c1438)),
];
const PANEL_EDGE: Color = rgb(0x9cc4dc);
const CAP: [(f32, Color); 2] = [(0.0, rgb(0xa8a8a8)), (1.0, rgb(0x707070))];
const CAP_EDGE: Color = rgb(0x303038);
const CAP_INK: Color = rgb(0x303038);

/// L'échelle des mots de la ligne des touches (0,75, ou 0,5 s'ils n'y tiennent pas) et sa largeur.
fn keys_fit(keys: &[(String, String)], font: &Font) -> (f32, f32) {
    let wide = |k: f32| -> f32 {
        (keys.iter())
            .map(|(key, action)| {
                let cap = (0.5 * text_width(font, key) + 5.0).max(9.0);
                cap + 3.0 + k * text_width(font, action) + KEYS_GAP
            })
            .sum::<f32>()
            - KEYS_GAP
    };
    // (La plaque déborde de 8 pixels de chaque côté.)
    let k = if wide(0.75) <= W - 24.0 { 0.75 } else { 0.5 };
    (k, wide(k))
}

/// Le code d'une lettre dans la police du jeu : celui de Windows-1252, l'écriture des textes latins
/// du jeu (`Œ`, U+0152, y est 0x8C) ; Latin-1 tel quel.
pub(crate) fn font_code(c: char) -> u16 {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match HIGH.iter().position(|&h| h == c) {
        Some(i) if u32::from(c) > 0xFF => 0x80 + i as u16,
        _ => c as u16,
    }
}

pub(crate) fn text_width(font: &Font, s: &str) -> f32 {
    s.chars()
        .map(|c| {
            let w = font.width(font.index(font_code(c)));
            (i32::from(w.left) + i32::from(w.glyph) + 1).max(0) as f32
        })
        .sum()
}

/// Ce qu'un tour envoie de la feuille du HUD : le rectangle qui a changé (`region`, `[x, y,
/// largeur, hauteur]` ; peint à ce tour ou au précédent) et ses pixels ([`Canvas::rgba_of`]),
/// la taille de toute la feuille, et si elle couvre la bande sous l'image (la disposition 4).
#[derive(Clone, Debug)]
pub struct HudFrame {
    pub rgba: Vec<u8>,
    pub region: [u32; 4],
    /// La zone peinte à ce tour (le reste de la feuille est transparent).
    pub painted: Option<[u32; 4]>,
    pub width: u32,
    pub height: u32,
    pub band: bool,
    /// Le HUD remplace l'écran du bas (au large, avec le
    /// tableau des pièces) : la fenêtre montre l'écran du haut seul. Sinon, la feuille ne porte
    /// que les étiquettes réduites.
    pub single_screen: bool,
    /// L'image au large est l'écran du bas de la DS, élargi (le HUD du Garage, 13.6) : la souris
    /// y est le stylet (son x moins les bandes des côtés).
    pub wide_touch: bool,
    /// L'image sous la feuille est un film : la fenêtre l'agrandit lissée, pas en pixels francs.
    pub smooth: bool,
    /// Les zones cliquables du HUD (le Garage, 13.6) : un clic dedans touche l'écran du bas de la
    /// DS à la place de la cible (le bouton que la zone redessine).
    pub hits: Vec<Hit>,
    /// Le chiffon de l'établi (13.6), que la fenêtre pose elle-même sous le stylet.
    pub cloth: Option<HudSprite>,
}

/// Une image qui suit le stylet : la fenêtre la pose à chaque image qu'elle montre (60 par
/// seconde et plus), là où est la souris, au lieu d'attendre la feuille du tour suivant (30 par
/// seconde : elle avançait par à-coups).
#[derive(Clone, Debug)]
pub struct HudSprite {
    /// Ce que montre l'image : une autre clé, une autre image.
    pub key: u32,
    /// RGBA, opacité non prémultipliée, et sa taille en pixels DS.
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
    /// Son coin par rapport au stylet, et le stylet du tour (pixels de l'écran du bas).
    pub offset: (f32, f32),
    pub at: (f32, f32),
}

/// Une zone cliquable du HUD : son rectangle sur l'image au large (pixels DS : x, y, largeur,
/// hauteur) et ce qu'elle touche sur l'écran du bas de la DS.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rect: [f32; 4],
    pub target: HitTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    /// Un toucher en (x, y).
    Tap(i32, i32),
    /// Une jauge qu'on tire : le stylet posé en (x, y) (sa poignée), puis il suit la souris en y
    /// sans quitter x.
    Drag(i32, i32),
    /// Une touche du jeu (ses bits), tenue tant que l'appui dure : un bouton que la DS n'avait pas
    /// au stylet.
    Key(u16),
    /// Une colonne, une pièce, une ligne du Garage désignée (une fois par appui).
    Pick(hadron_sim::garage::Pick),
    /// Rien : une plaque du HUD posée là où la DS a un bouton.
    Block,
}

/// Un appui (souris, ou stylet à la manette) sur l'image au large : il garde jusqu'au relâcher ce
/// qu'il a trouvé en se posant. Un geste commencé sur le Robo (frotter, tourner une pièce) passe
/// donc sur nos boutons sans les toucher, et un bouton pressé ne devient pas un geste.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press(Option<Option<HitTarget>>);

impl Press {
    /// L'appui posé : sur la zone `hit`, sinon au point `x` de l'écran du bas (hors de lui, dans
    /// les bandes des côtés : rien). Sans effet s'il dure déjà ; rend ce qu'il désigne en se
    /// posant.
    pub fn down(&mut self, hit: Option<HitTarget>, x: i32) -> Option<hadron_sim::garage::Pick> {
        if self.0.is_some() {
            return None;
        }
        let outside = !(0..256).contains(&x);
        self.0 = Some(hit.or(outside.then_some(HitTarget::Block)));
        match hit {
            Some(HitTarget::Pick(pick)) => Some(pick),
            _ => None,
        }
    }

    pub fn up(&mut self) {
        self.0 = None;
    }

    /// Où l'appui touche l'écran du bas quand il est en (x, y) ; `None` : nulle part.
    pub fn touch(&self, (x, y): (i32, i32)) -> Option<(i32, i32)> {
        match self.0? {
            None => Some((x.clamp(0, 255), y.clamp(0, 191))),
            Some(HitTarget::Tap(tx, ty)) => Some((tx, ty)),
            Some(HitTarget::Drag(tx, _)) => Some((tx, y.clamp(0, 191))),
            Some(HitTarget::Key(_) | HitTarget::Pick(_) | HitTarget::Block) => None,
        }
    }

    /// Un geste sur l'écran du bas (pas un bouton) : le stylet suit l'appui.
    pub fn is_free(&self) -> bool {
        self.0 == Some(None)
    }

    /// Les touches du jeu que l'appui tient.
    pub fn keys(&self) -> u16 {
        match self.0 {
            Some(Some(HitTarget::Key(keys))) => keys,
            _ => 0,
        }
    }
}

impl HudFrame {
    /// La zone cliquable sous le point (x, y) de l'image au large, s'il y en a une.
    pub fn hit_at(&self, x: f32, y: f32) -> Option<HitTarget> {
        self.hits
            .iter()
            .find(|h| {
                let [hx, hy, w, ht] = h.rect;
                (hx..hx + w).contains(&x) && (hy..hy + ht).contains(&y)
            })
            .map(|h| h.target)
    }
}

/// La période de la pulsation de la Fusion pleine, en tours (1,1 s, comme la maquette).
const PULSE_TOURS: f64 = 1.1 * 29.9;

/// Le peintre du HUD, gardé d'un tour à l'autre par le fil du jeu : sa feuille (réutilisée,
/// effacée là où elle a été peinte) et la zone peinte au tour d'avant, que la feuille suivante
/// doit aussi renvoyer pour l'effacer (un halo qui disparaît). La fenêtre écrit chaque
/// [`HudFrame`] reçu, dans l'ordre : sa texture suit la feuille.
///
/// Image : un tableau noir qu'on efface et redessine à chaque tour, au lieu d'en acheter un
/// neuf ; et on n'envoie que le coin qui a changé.
#[derive(Default)]
pub struct HudPainter {
    canvas: Option<Canvas>,
    /// La luminosité du dernier envoi ([`HudValues::light`], posée sur les octets envoyés).
    light: f32,
}

impl HudPainter {
    /// Un autre peintre a envoyé sa feuille à la fenêtre : la prochaine part entière.
    pub fn forget(&mut self) {
        self.canvas.iter_mut().for_each(Canvas::forget);
    }

    /// La feuille du HUD du tour n° `tour` (qui fait battre la pulsation) selon les réglages ;
    /// `None` : pas de HUD dessiné (l'écran du bas du jeu, ou pas d'écran large). La finesse suit
    /// la haute définition (de 2 à 4 pixels par pixel DS).
    pub fn frame(
        &mut self,
        settings: &crate::enhancements::Enhancements,
        v: &HudValues,
        art: &HudArt,
        tour: u64,
    ) -> Option<HudFrame> {
        // Le HUD dessiné (une disposition, le tableau des pièces), ou des étiquettes réduites.
        // Masqué : le haut seul, rien de dessiné, quelle que soit la disposition (la survie
        // comprise).
        let hidden = settings.hud_hidden;
        let filled = v.board || !v.keys.is_empty();
        let single_screen = hidden || filled;
        if !settings.view().wide || (!single_screen && v.labels.is_empty()) {
            return None;
        }
        let look = Look::of(settings, tour);
        // Au plus 4 : la carte graphique lisse en agrandissant, et le dessin coûte le carré de
        // la finesse.
        let scale = u32::from(settings.resolution).clamp(2, 4);
        let band = single_screen && !hidden && v.board && settings.hud == HudStyle::Band;
        let cv = match &mut self.canvas {
            Some(cv) if (cv.width, cv.height) == Canvas::size(scale, band) => cv,
            // Une autre taille : une feuille neuve, et une texture neuve (vide) chez la fenêtre.
            slot => slot.insert(Canvas::new(scale, band)),
        };
        let style = (single_screen && !hidden && v.board).then_some(settings.hud);
        let label_size = f32::from(settings.label_size.clamp(10, 100)) / 100.0;
        // La survie (choix du développeur, 2026-12-16) : comme sur la DS, les armes et la vitesse
        // cachées, sauf réglage ; sa série montrée ou non, à part.
        let items = match (v.survive, settings.hud.has_items()) {
            (Some(_), has) if !settings.survive_robo => HudItems {
                fusion: !has || settings.hud_items.fusion,
                ..HudItems::NONE
            },
            (_, true) => settings.hud_items,
            (_, false) => HudItems::default(),
        };
        let without;
        let v = if v.survive.is_some() && !settings.survive_score {
            without = HudValues {
                survive: None,
                ..v.clone()
            };
            &without
        } else {
            v
        };
        let counting = settings.fps_counter != crate::enhancements::Counter::Off;
        let below = if counting { FPS_COUNTER } else { 0.0 };
        // (La luminosité est posée sur les octets envoyés : changée, ils repartent tous.)
        let faded = std::mem::replace(&mut self.light, v.light) != v.light;
        cv.redraw(faded, |cv| {
            draw_on(cv, style, v, items, art, look);
            if single_screen && !hidden {
                let mut p = Painter { cv, art, v, look };
                p.keys_line();
                p.start_icon();
            }
            cv.labels(&v.labels, label_size, below);
        });
        let mut frame = send(cv, band, single_screen);
        if v.demo && single_screen {
            frame.wide_touch = true;
            frame.hits = vec![Hit {
                rect: [0.0, 0.0, W, H],
                target: HitTarget::Tap(128, 96),
            }];
        }
        if v.light < 1.0 {
            for px in frame.rgba.as_chunks_mut::<4>().0 {
                px[3] = (f32::from(px[3]) * v.light) as u8;
            }
        }
        Some(frame)
    }
}

/// Le colis de la feuille `cv` refaite à ce tour ([`Canvas::redraw`]) : sa zone changée seule.
pub(crate) fn send(cv: &Canvas, band: bool, single_screen: bool) -> HudFrame {
    let (region, rgba) = cv.changes();
    HudFrame {
        rgba,
        region,
        painted: cv.painted_rect(),
        width: cv.width,
        height: cv.height,
        band,
        single_screen,
        wide_touch: false,
        smooth: false,
        hits: Vec::new(),
        cloth: None,
    }
}

/// Le HUD d'un tour dans la disposition `style`, sur une feuille
/// neuve de `scale` pixels par pixel DS : la largeur de l'image au large, sa hauteur (plus la
/// bande pour [`HudStyle::Band`]).
pub fn draw(
    style: HudStyle,
    v: &HudValues,
    items: HudItems,
    art: &HudArt,
    look: Look,
    scale: u32,
) -> Canvas {
    let mut cv = Canvas::new(scale, style == HudStyle::Band);
    draw_on(&mut cv, Some(style), v, items, art, look);
    cv
}

/// Le HUD d'un tour sur la feuille `cv` (effacée) ; `style` : `None`, rien de dessiné.
fn draw_on(
    cv: &mut Canvas,
    style: Option<HudStyle>,
    v: &HudValues,
    items: HudItems,
    art: &HudArt,
    look: Look,
) {
    let Some(style) = style else { return };
    let mut p = Painter { cv, art, v, look };
    match style {
        HudStyle::Band => p.band(items),
        HudStyle::BandOver => {
            p.cv.dy = -(BAND as f32);
            p.band(items);
            // (Les étiquettes et la pendule, posées ensuite, ne suivent pas la bande.)
            p.cv.dy = 0.0;
        }
        HudStyle::Column => {
            p.column(items);
            p.survive_plate();
        }
        HudStyle::Plates => {
            p.plates(items);
            p.survive_plate();
        }
    }
}

#[cfg(test)]
mod font_code_tests {
    #[test]
    fn windows_1252_letters_take_their_font_code() {
        assert_eq!(super::font_code('Œ'), 0x8C);
        assert_eq!(super::font_code('œ'), 0x9C);
        assert_eq!(super::font_code('é'), 0xE9);
        assert_eq!(super::font_code('ß'), 0xDF);
        assert_eq!(super::font_code('A'), 0x41);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une feuille qui ne change pas ne s'envoie plus ; un seul carré qui change n'envoie que ses
    /// bandes ; après un autre peintre ([`Canvas::forget`]), elle repart entière.
    #[test]
    fn only_what_changes_is_sent() {
        let mut cv = Canvas::new(4, false);
        let send = |cv: &mut Canvas, forget: bool, red: f32| -> [u32; 4] {
            if forget {
                cv.forget();
            }
            cv.redraw(false, |cv| {
                let blue = Paint::Solid([0.0, 0.0, 1.0, 1.0]);
                cv.rect(0.0, 0.0, W, H, &blue);
                cv.rect(10.0, 100.0, 4.0, 4.0, &Paint::Solid([red, 0.0, 0.0, 1.0]));
            });
            cv.changes().0
        };
        let whole = [0, 0, cv.width, cv.height];
        assert_eq!(send(&mut cv, false, 0.5), whole, "la première");
        assert_eq!(send(&mut cv, false, 0.5), [0; 4], "rien n'a changé");
        let [_, y, _, h] = send(&mut cv, false, 0.6);
        assert!(
            y <= 400 && y + h >= 416 && h <= 2 * BAND_ROWS + 2,
            "{y} {h}"
        );
        assert_eq!(send(&mut cv, true, 0.6), whole, "après un autre peintre");
    }

    fn without(item: Item) -> HudItems {
        let mut items = HudItems::default();
        *items.get_mut(item) = false;
        items
    }

    /// 3 : un élément retiré, les suivants remontent ; la Fusion absente du combat ne laisse
    /// pas de trou.
    #[test]
    fn the_column_closes_up_upwards() {
        let all = column_slots(HudItems::default(), true);
        assert_eq!(
            all,
            vec![
                (Item::Gun, 51.0),
                (Item::Bomb, 81.0),
                (Item::Pod, 111.0),
                (Item::Fusion, 141.0),
                (Item::Speed, 172.0)
            ]
        );
        let no_gun = column_slots(without(Item::Gun), true);
        assert_eq!(no_gun[0], (Item::Bomb, 51.0));
        assert_eq!(no_gun.last(), Some(&(Item::Speed, 142.0)));
        let no_fusion = column_slots(HudItems::default(), false);
        assert_eq!(no_fusion.last(), Some(&(Item::Speed, 141.0)));
    }

    /// 6 : une plaque retirée, les suivantes se serrent à gauche ; la vitesse reste à droite.
    #[test]
    fn the_plates_close_up_to_the_left() {
        let all = plate_slots(HudItems::default(), true);
        let xs: Vec<f32> = all.iter().map(|s| s.1).collect();
        assert_eq!(xs, vec![4.0, 68.0, 132.0, 196.0, 260.0]);
        let no_bomb = plate_slots(without(Item::Bomb), true);
        assert_eq!(
            no_bomb,
            vec![
                (Item::Gun, 4.0),
                (Item::Pod, 68.0),
                (Item::Fusion, 132.0),
                (Item::Speed, 260.0)
            ]
        );
    }

    /// Chaque disposition dessinée avec les chiffres des maquettes (gun 85 %, bomb 55 %, deux
    /// pods, 183 hm/s, Fusion à 35 % puis pleine), posée sur un fond bleu et rangée dans
    /// `out/hud_wide/` pour la comparer aux maquettes ; chacune peint quelque chose. Sans ROM,
    /// test ignoré.
    #[test]
    fn every_style_draws_something() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let rom = Rom::from_bytes(bytes).expect("ROM");
        let art = HudArt::load(&rom).expect("images du HUD");
        let out = root.join("out/hud_wide");
        std::fs::create_dir_all(&out).expect("dossier");
        // (Et la taille réduite à 70 % : chaque disposition dans son coin.)
        for (name, fill, full, size) in [
            ("35", 0.35, false, 1.0),
            ("pleine", 1.0, true, 1.0),
            ("taille70", 0.35, false, 0.7),
        ] {
            let v = HudValues {
                board: true,
                survive: None,
                keys: Vec::new(),
                demo: false,
                to_start: false,
                light: 1.0,
                labels: Vec::new(),
                gun: Bar {
                    fill: 0.85,
                    waiting: false,
                },
                bomb: Bar {
                    fill: 0.55,
                    waiting: false,
                },
                pods: (2, 2),
                speed: 183,
                fusion: Some(FusionGauge {
                    fill,
                    live: true,
                    full,
                }),
            };
            let look = Look {
                opacity: 0.8,
                pulse: 1.0,
                size,
                clock: 0.0,
                language: crate::enhancements::Language::English,
            };
            for style in HudStyle::ALL {
                let cv = draw(style, &v, HudItems::default(), &art, look, 4);
                let painted = cv.bands.iter().flatten().filter(|c| c[3] > 0.0).count();
                assert!(painted > 1000, "{style:?} : rien de peint");
                // Sur un fond bleu, comme l'arène.
                let rgba: Vec<u8> = cv
                    .bands
                    .iter()
                    .flatten()
                    .flat_map(|c| {
                        let under = [0.1, 0.35, 0.6];
                        [0, 1, 2]
                            .map(|i| ((c[i] + under[i] * (1.0 - c[3])) * 255.0) as u8)
                            .into_iter()
                            .chain([255])
                    })
                    .collect();
                image::save_buffer(
                    out.join(format!("{style:?}_{name}.png")),
                    &rgba,
                    cv.width,
                    cv.height,
                    image::ColorType::Rgba8,
                )
                .expect("PNG");
            }
        }
    }

    /// La survie (13.6) : les armes cachées ou non, la série montrée ou non, chacune à part, dans les
    /// quatre dispositions ; la série tient dans sa place dans les cinq langues ; les photos dans
    /// `out/hud_wide/survie_*.png`. Sans ROM, test ignoré.
    #[test]
    fn the_survival_hud_fits_and_hides_each_part() {
        use crate::enhancements::{Enhancements, Language};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let art = HudArt::load(&Rom::from_bytes(bytes).expect("ROM")).expect("images du HUD");
        let out = root.join("out/hud_wide");
        std::fs::create_dir_all(&out).expect("dossier");
        let bar = Bar {
            fill: 0.6,
            waiting: false,
        };
        let mut v = HudValues {
            board: true,
            survive: None,
            keys: Vec::new(),
            demo: false,
            to_start: false,
            light: 1.0,
            labels: Vec::new(),
            gun: bar,
            bomb: bar,
            pods: (3, 2),
            speed: 183,
            fusion: Some(FusionGauge {
                fill: 1.0,
                live: true,
                full: true,
            }),
        };
        let settings = |hud, robo, score| Enhancements {
            resolution: 4,
            widescreen: true,
            hud,
            survive_robo: robo,
            survive_score: score,
            europe: Some("europe".into()),
            ..Default::default()
        };
        let sheet = |s: &Enhancements, v: &HudValues| {
            let frame = HudPainter::default().frame(s, v, &art, 0).expect("feuille");
            let mut whole = vec![0u8; (4 * frame.width * frame.height) as usize];
            let [x, y, w, h] = frame.region;
            for row in 0..h {
                let at = (4 * ((y + row) * frame.width + x)) as usize;
                let from = (4 * row * w) as usize;
                whole[at..at + 4 * w as usize]
                    .copy_from_slice(&frame.rgba[from..from + 4 * w as usize]);
            }
            (whole, frame.width, frame.height)
        };
        for style in HudStyle::ALL {
            let plain = sheet(&settings(style, true, true), &v);
            // Hors de la survie, les deux réglages ne changent rien.
            assert!(
                plain == sheet(&settings(style, false, false), &v),
                "{style:?}"
            );
            v.survive = Some(SurviveScore {
                wins: 13,
                cents: 1000,
            });
            let [all, robo, score, none] =
                [(true, true), (true, false), (false, true), (false, false)]
                    .map(|(robo, score)| sheet(&settings(style, robo, score), &v));
            assert!(robo == plain, "{style:?} : sans la série, le HUD ordinaire");
            assert!(all != robo && score != none && all != score, "{style:?}");
            for (name, (rgba, w, h)) in [("tout", &all), ("serie", &score), ("rien", &none)] {
                let on_blue: Vec<u8> = (rgba.as_chunks::<4>().0.iter())
                    .flat_map(|p| {
                        let a = f32::from(p[3]) / 255.0;
                        let under = [25.0, 89.0, 153.0];
                        let c = [0, 1, 2].map(|i| (f32::from(p[i]) + under[i] * (1.0 - a)) as u8);
                        [c[0], c[1], c[2], 255]
                    })
                    .collect();
                let file = out.join(format!("survie_{style:?}_{name}.png"));
                image::save_buffer(file, &on_blue, *w, *h, image::ColorType::Rgba8).expect("PNG");
            }
            v.survive = None;
        }
        // Les places : entre la lame et la vitesse (la bande posée sur l'arène, la plus étroite), et
        // à la place des armes.
        for language in Language::ALL {
            let most = SurviveScore {
                wins: 999,
                cents: 512_000,
            };
            let [count, _] = most.texts(language);
            let cash = &reward_text(512_000);
            let wide = |s: &str, k: f32| k * text_width(&art.font, s);
            let gap = W - 4.0 - wide("999 hm/s", 1.0) - 2.0 - (BLADE_AT + 36.0 + 4.0);
            assert!(
                wide(&count, 0.5) <= gap,
                "{count} : {} > {gap}",
                wide(&count, 0.5)
            );
            assert!(wide(cash, 0.5) <= gap, "{cash} : {gap}");
            let long = 8.0 + wide(&count, 1.0) + 12.0 + wide(cash, 1.0);
            assert!(long <= BLADE_AT - 4.0, "{count} {cash} : {long}");
        }
    }

    /// La ligne des touches du rêve tient dans l'image avec les mots des cinq langues et des cinq
    /// configurations ; aucune n'y dit un bouton qui ne fait rien. Sans les ROM, test ignoré.
    #[test]
    fn the_dream_keys_fit_every_language() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| {
            let bytes = std::fs::read(root.join(name)).ok()?;
            Some(Rom::from_bytes(bytes).expect("ROM"))
        };
        let (Some(usa), Some(europe)) = (read("rom/cra-usa.nds"), read("rom/cra-europe.nds"))
        else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let font = hadron_assets::load_pause_art(&usa).expect("police").font;
        for code in ["en", "fr", "de", "es", "it"] {
            let mut rom = usa.clone();
            if code != "en" {
                hadron_assets::use_europe_language(&mut rom, &europe, code).expect("langue");
            }
            for config in 0..5 {
                let panel = hadron_assets::load_key_panel(&rom, config).expect("panneau");
                let screen = crate::key_panel::KeyPanelScreen::new(&panel);
                let keys = screen.actions();
                assert!(keys.len() == 6, "{code}, {config} : {keys:?}");
                let (_, wide) = keys_fit(keys, &font);
                assert!(wide <= W - 24.0, "{code}, {config} : {wide}");
            }
        }
    }

    /// La pendule et une étiquette réduite gardent leur hauteur dans toutes les dispositions (avec la
    /// bande posée sur l'arène, elles montaient de 22 pixels) ; la pendule est au bord droit, et
    /// descend sous le compteur d'images. Sans ROM, test ignoré.
    #[test]
    fn the_clock_keeps_its_corner_in_every_style() {
        use crate::enhancements::{Counter, Enhancements};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let art = HudArt::load(&Rom::from_bytes(bytes).expect("ROM")).expect("images du HUD");
        let image = |place, left, top| LabelImage {
            anchor: (left, top),
            left,
            top,
            w: 10,
            h: 10,
            px: vec![Some([255, 0, 255]); 100],
            bright: 0,
            place,
        };
        // La feuille comme le jeu la peint ; l'image, seule de ce rose : son rectangle.
        let drawn = |style, label: LabelImage, fps_counter| {
            let settings = Enhancements {
                resolution: 4,
                widescreen: true,
                hud: style,
                fps_counter,
                ..Default::default()
            };
            let v = HudValues {
                board: true,
                ..HudValues::labels_only(vec![label])
            };
            let frame = HudPainter::default().frame(&settings, &v, &art, 0);
            let frame = frame.expect("feuille");
            let [rx, ry, rw, _] = frame.region;
            let pink: Vec<(u32, u32)> = (frame.rgba.as_chunks::<4>().0.iter().enumerate())
                .filter(|(_, p)| **p == [255, 0, 255, 255])
                .map(|(k, _)| (rx + k as u32 % rw, ry + k as u32 / rw))
                .collect();
            let x = pink.iter().map(|p| p.0).min().expect("l'image");
            let y = pink.iter().map(|p| p.1).min().expect("l'image");
            let w = pink.iter().map(|p| p.0).max().expect("l'image") + 1 - x;
            let h = pink.iter().map(|p| p.1).max().expect("l'image") + 1 - y;
            ([x, y, w, h], frame.width)
        };
        for style in HudStyle::ALL {
            let clock = image(Place::Clock, 240, 2);
            let ([x, y, w, h], wide) = drawn(style, clock.clone(), Counter::Off);
            assert_eq!((wide - x - w, y, w, h), (4 * 6, 4 * 2, 40, 40), "{style:?}");
            let ([_, under, ..], _) = drawn(style, clock, Counter::Fps);
            assert_eq!(under, 4 * 9, "{style:?} : sous le compteur d'images");
            let ([_, y, ..], _) = drawn(style, image(Place::Robo, 60, 100), Counter::Off);
            assert_eq!(y, 4 * 100, "{style:?} : l'étiquette");
        }
    }

    /// Le peintre ne renvoie que ce qui a changé : la texture recomposée comme la fenêtre le
    /// fait (chaque rectangle écrit à sa place, dans l'ordre) est, à chaque tour, la feuille
    /// dessinée de zéro ; à travers une jauge pleine (le halo) puis entamée, la vitesse qui
    /// change, un élément retiré (la colonne qui remonte, les plaques qui se serrent). Sans ROM, test
    /// ignoré.
    #[test]
    fn the_sent_regions_rebuild_the_whole_sheet() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let rom = Rom::from_bytes(bytes).expect("ROM");
        let art = HudArt::load(&rom).expect("images du HUD");
        let values = |fill: f32, speed: i32| HudValues {
            board: true,
            survive: None,
            keys: Vec::new(),
            demo: false,
            to_start: false,
            light: 1.0,
            labels: Vec::new(),
            gun: Bar {
                fill: 0.85,
                waiting: false,
            },
            bomb: Bar {
                fill: 0.55,
                waiting: true,
            },
            pods: (2, 1),
            speed,
            fusion: Some(FusionGauge {
                fill,
                live: true,
                full: fill >= 1.0,
            }),
        };
        // La colonne sans le gun : la zone peinte rétrécit (la vitesse remonte), l'ancienne
        // place doit être effacée.
        for style in [
            HudStyle::Band,
            HudStyle::BandOver,
            HudStyle::Column,
            HudStyle::Plates,
        ] {
            let mut settings = crate::enhancements::Enhancements {
                resolution: 4,
                widescreen: true,
                hud: style,
                ..Default::default()
            };
            let mut painter = HudPainter::default();
            let mut texture: Vec<u8> = Vec::new();
            let steps = [
                (1.0, 183, true),
                (0.35, 183, true),
                (0.35, 52, true),
                (0.35, 52, false),
            ];
            for (tour, (fill, speed, gun)) in steps.into_iter().enumerate() {
                settings.hud_items.gun = gun;
                let v = values(fill, speed);
                let frame = painter
                    .frame(&settings, &v, &art, tour as u64)
                    .expect("feuille");
                let w = frame.width as usize;
                texture.resize(4 * w * frame.height as usize, 0);
                let [x, y, rw, rh] = frame.region.map(|n| n as usize);
                for row in 0..rh {
                    let at = 4 * ((y + row) * w + x);
                    texture[at..at + 4 * rw].copy_from_slice(&frame.rgba[4 * row * rw..][..4 * rw]);
                }
                let look = Look::of(&settings, tour as u64);
                let items = if style.has_items() {
                    settings.hud_items
                } else {
                    HudItems::default()
                };
                let fresh = draw(style, &v, items, &art, look, 4).to_rgba();
                assert!(
                    texture == fresh,
                    "{style:?}, tour {tour} : texture ≠ feuille de zéro"
                );
            }
        }
    }

    /// Le remplissage lissé : un carré qui couvre un pixel de la feuille à moitié le colore à
    /// moitié ; tout couvert, entièrement.
    /// Un appui garde ce qu'il a trouvé en se posant : le frottement commencé sur le Robo traverse
    /// un bouton sans le toucher, un bouton pressé reste pressé quand la souris glisse, une plaque
    /// ne touche rien.
    #[test]
    fn a_press_keeps_what_it_found() {
        let tap = Some(HitTarget::Tap(16, 48));
        let mut press = Press::default();
        assert_eq!(press.touch((5, 5)), None, "rien de posé");
        press.down(None, 100);
        press.down(tap, 100);
        assert_eq!(press.touch((90, 80)), Some((90, 80)), "le geste continue");
        assert_eq!(
            press.touch((-20, 200)),
            Some((0, 191)),
            "au bord de l'écran"
        );
        press.up();
        press.down(tap, 100);
        assert_eq!(press.touch((90, 80)), Some((16, 48)), "le bouton");
        press.up();
        press.down(None, 300);
        assert_eq!(press.touch((100, 80)), None, "posé hors de l'écran du bas");
        press.up();
        press.down(Some(HitTarget::Key(2)), 100);
        assert_eq!((press.touch((100, 80)), press.keys()), (None, 2));
        press.up();
        let line = hadron_sim::garage::Pick::Line(4);
        let hit = Some(HitTarget::Pick(line));
        assert_eq!(press.down(hit, 100), Some(line), "désignée une fois");
        assert_eq!(press.down(hit, 100), None, "pas à chaque tour de l'appui");
        assert_eq!(press.touch((100, 80)), None);
        press.up();
        assert_eq!(press.keys(), 0);
    }

    /// Une forme creuse se remplit sans son creux (la silhouette de l'établi).
    #[test]
    fn a_hollow_shape_keeps_its_notch() {
        let mut cv = Canvas::new(1, false);
        // Un U : 10 de large, son creux de 4 au milieu du haut.
        let u = [
            (10.0, 10.0),
            (13.0, 10.0),
            (13.0, 17.0),
            (17.0, 17.0),
            (17.0, 10.0),
            (20.0, 10.0),
            (20.0, 20.0),
            (10.0, 20.0),
        ];
        cv.fill(&u, &Paint::Solid(INK));
        let alpha = |x: u32, y: u32| cv.line(y as usize)[x as usize][3];
        assert_eq!(
            [alpha(11, 12), alpha(15, 12), alpha(18, 12)],
            [1.0, 0.0, 1.0]
        );
        assert_eq!(alpha(15, 18), 1.0, "le fond du U");
    }

    /// L'intérieur d'une lettre est plein à toute échelle et toute place : ses cases voisines,
    /// à cheval sur un pixel de la feuille, ne laissent pas de couture. Témoin : les mêmes cases
    /// peintes une à une en laissent.
    #[test]
    fn a_letter_has_no_seams_inside() {
        for (scale, zoom, x) in [
            (4, 0.65, 10.3),
            (4, 0.45, 10.0),
            (3, 0.5, 10.1),
            (2, 0.75, 9.9),
        ] {
            let least = |cv: &Canvas| {
                let cell = scale as f32 * zoom;
                let left = x * scale as f32;
                // Les pixels entièrement dans le carré de 6 × 6 cases.
                let (a, b) = (left.ceil() as u32, (left + 6.0 * cell).floor() as u32);
                let top = 10 * scale;
                let bottom = (top as f32 + 6.0 * cell).floor() as u32;
                (top..bottom)
                    .flat_map(|y| (a..b).map(move |x| (x, y)))
                    .map(|(x, y)| cv.line(y as usize)[x as usize][3])
                    .fold(1.0, f32::min)
            };
            let sheet = || {
                let mut cv = Canvas::new(scale, false);
                (cv.zoom, cv.anchor) = (zoom, (x, 10.0));
                cv
            };
            let mut whole = sheet();
            whole.stencil(&[true; 36], 6, (x, 10.0), INK);
            assert!(
                least(&whole) > 0.999,
                "×{scale} à {zoom} : {}",
                least(&whole)
            );
            let mut apart = sheet();
            for k in 0..36 {
                let at = (x + (k % 6) as f32, 10.0 + (k / 6) as f32);
                apart.rect(at.0, at.1, 1.0, 1.0, &Paint::Solid(INK));
            }
            assert!(least(&apart) < 0.95, "témoin ×{scale} à {zoom}");
        }
    }

    #[test]
    fn a_half_covered_pixel_is_half_painted() {
        let mut cv = Canvas::new(1, false);
        cv.rect(10.0, 10.0, 0.5, 1.0, &Paint::Solid(INK));
        cv.rect(20.0, 10.0, 1.0, 1.0, &Paint::Solid(INK));
        let alpha = |x: u32, y: u32| cv.line(y as usize)[x as usize][3];
        assert!((alpha(10, 10) - 0.5).abs() < 1e-6);
        assert!((alpha(20, 10) - 1.0).abs() < 1e-6);
        assert_eq!(alpha(11, 10), 0.0);
    }
}
