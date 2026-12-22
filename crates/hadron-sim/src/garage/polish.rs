//! *Polish Robo* : l'écran du nettoyage (`BrushScreen`, objet de scène + `0xF794` ; EXP-067,
//! Garage, G5 partie c).
//!
//! Image : on pose le Robo sur l'établi et on le frotte avec un chiffon. Douze taches couvrent
//! le Robo, chacune avec son compteur de boue. On touche l'endroit à nettoyer, la caméra s'en
//! approche (le gros plan) ; chaque va-et-vient du stylet dans la fenêtre de la tache retire un
//! peu de boue (*Normal* − 2, *Super* − 6), ou en ajoute (*Dirty* + 1). La croix mène à la
//! tache voisine ; B ou L reviennent à la vue d'ensemble, d'où B ou la flèche du coin
//! referment l'établi. Rien n'est écrit dans la partie avant la sortie.
//!
//! Ici, la logique seule, tour par tour, dans l'ordre du jeu (`BrushScreenUpdate`,
//! `BrushOverviewHandler`, `BrushZoomHandler`, puis le rayon du dessin) ; la caméra, les
//! sprites et le dessin sont au client. Le rayon (quelle tache est sous le stylet) a besoin des
//! modèles de touche posés : il est demandé à un [`Picker`]. Fiche :
//! `docs/re/systems/garage-polish.md`.

use super::Touch;
use super::top::{Sprite, Step, bits};
use crate::adventure::{Pad, keys};
use crate::bg_effect::{BgEffects, state as fx};
use crate::rand::Rand;

/// « Aucune » (tache, voisine, os).
pub const NONE: u16 = 0x7FFF;

/// Les sons (`SoundCommonSePlay(1, n)`) `[CRA][CONFIRMÉ EXP-067 G5 a]`.
pub mod sounds {
    /// Le chiffon choisi.
    pub const CLOTH: u8 = 7;
    /// Retour à la vue d'ensemble, sortie.
    pub const BACK: u8 = 8;
    /// Une tache visée (rayon, croix, flèche, A).
    pub const SPOT: u8 = 9;
    /// Un pas de frottement : `RUB + rang` (0 à 3) de la tache après le pas.
    pub const RUB: u8 = 0x1E;
    /// « All clean! ».
    pub const ALL_CLEAN: u8 = 0x22;
}

/// Les drapeaux `+0xBC` `[CRA][code lu]`.
pub mod flags {
    /// Le rayon est à lancer au dessin.
    pub const PICK: u32 = 4;
    /// La pièce de la tache est saisie (`BrushPartGrab`).
    pub const GRABBED: u32 = 8;
    /// La tache frottée vient d'être propre.
    pub const SPOT_CLEAN: u32 = 0x10;
    /// Le Robo vient d'être tout propre.
    pub const ALL_CLEAN: u32 = 0x20;
}

/// Les trois chiffons (`+0xC0`) : *Normal*, *Super*, *Dirty* (objets ITM04, ITM05, ITM06).
pub const NORMAL: usize = 0;
pub const SUPER: usize = 1;
pub const DIRTY: usize = 2;

/// Ce que `cmn001` règle pour l'établi `[CRA][code lu ; CONFIRMÉ EXP-067 G5 a]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Le seuil du mouvement du stylet (`+0x640` : 3 ; comparé au carré).
    pub move_threshold: i32,
    /// L'usure qui use un *Super* (`+0x644` : 350).
    pub super_life: i32,
    /// La quantité par pas de chaque chiffon (`+0x660`, `+0x664`, `+0x668` : − 2, − 6, + 1).
    pub amounts: [i32; 3],
}

/// La table des segments d'un corps (`EndRoboInitSegmentsKind0`, `0x0210473C`, `0x02104458`,
/// choisie par le s16 `+0x20` de sa fiche) `[CRA][code lu ; CONFIRMÉ EXP-067 G5 a, lignes J]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentTable {
    /// Les segments de chacun des 20 os (`HiRoboJoint + 0x1DC`, 5 au plus).
    pub bones: [[u16; 5]; 20],
    /// Les 8 voisines de chaque segment (droite, haut-droite, haut, haut-gauche, gauche,
    /// bas-gauche, bas, bas-droite).
    pub neighbours: [[u16; 8]; 12],
    /// La remplaçante d'un segment absent (`+0x3C`).
    pub replacement: [u16; 12],
}

const N: u16 = NONE;

/// Les voisines de la variante 0 (les plus courantes), reprises par les autres.
const NEIGHBOURS_0: [[u16; 8]; 12] = [
    [3, N, N, N, 5, 5, 1, 3],
    [3, 3, 0, 5, 5, 6, 2, 4],
    [4, 3, 1, 5, 6, 9, 7, 7],
    [11, N, 0, 0, 1, 1, 4, N],
    [11, N, 3, 1, 7, 8, N, N],
    [1, 0, 0, N, 11, N, 6, 1],
    [9, 1, 5, N, 11, N, N, 10],
    [4, 4, 2, 2, 9, 10, 8, N],
    [N, 4, 7, 9, 10, N, N, N],
    [7, 2, 2, 6, 6, N, 10, 8],
    [8, 7, 9, 6, N, N, N, N],
    [5, N, N, N, 3, N, N, N],
];

impl SegmentTable {
    /// La variante `kind` (0, 1 ou 2 ; une autre valeur : 0).
    pub fn of_kind(kind: i16) -> Self {
        let one = |s: u16| [s, N, N, N, N];
        // Variante 0 : les os du corps, des bras et des jambes.
        let mut bones = [[N; 5]; 20];
        for (bone, seg) in [
            (2, 1),
            (3, 0),
            (5, 3),
            (6, 4),
            (7, 4),
            (8, 5),
            (9, 6),
            (10, 6),
            (11, 11),
            (13, 2),
            (14, 7),
            (15, 8),
            (16, 8),
            (17, 9),
            (18, 10),
            (19, 10),
        ] {
            bones[bone] = one(seg);
        }
        let mut table = Self {
            bones,
            neighbours: NEIGHBOURS_0,
            replacement: [N; 12],
        };
        match kind {
            1 => {
                // `MG_01`, `FV_02` : la poitrine porte les segments 1 et 0, la tête aucun.
                table.bones[2] = [1, 0, N, N, N];
                table.bones[3] = [N; 5];
                table.neighbours[0] = [N; 8];
                table.replacement[0] = 1;
                table.neighbours[1] = [3, N, N, N, 5, 6, 2, 4];
                table.neighbours[3] = [11, N, N, N, 1, 1, 4, N];
                table.neighbours[5] = [1, N, N, N, 11, N, 6, 1];
            }
            2 => {
                // `SP_03` : le ventre porte les segments 2, 7 et 9 ; plus de jambes.
                table.bones[13] = [2, 7, 9, N, N];
                for bone in 14..20 {
                    table.bones[bone] = [N; 5];
                }
                table.neighbours[1] = [3, 3, 0, 5, 5, N, 2, N];
                table.neighbours[2] = [4, 3, 1, 5, 6, N, N, N];
                table.neighbours[4] = [11, N, 3, 1, 2, N, N, N];
                table.neighbours[6] = [2, 1, 5, N, 11, N, N, N];
                for seg in 7..=10 {
                    table.neighbours[seg] = [N; 8];
                }
                table.replacement[10] = 2;
            }
            _ => {}
        }
        table
    }

    /// Le premier os qui porte le segment `seg` (`HiRoboSegment + 4`, `joint_a`).
    pub fn bone_of(&self, seg: u16) -> Option<usize> {
        (0..20).find(|&b| self.bones[b].contains(&seg))
    }
}

/// Les segments du Robo : la table, les seuils et les compteurs (`HiRoboSegments`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segments {
    pub table: SegmentTable,
    /// 8 seuils cumulés (`EndRoboBuildSegThresholds`).
    pub thresholds: [i32; 8],
    /// Les 12 compteurs (`+0x20 + 0x40 n`).
    pub values: [i32; 12],
}

/// Les niveaux de saleté des cinq pièces (cases de la partie : corps `+0x10..+0x16`, gun, bombe,
/// pod `+2`, jambes `+4`, `+5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    pub body: [u8; 7],
    pub gun: u8,
    pub bomb: u8,
    pub pod: u8,
    pub legs: [u8; 2],
}

/// La tache de chaque niveau du corps (`EndRoboSegValsBody`) : `+0x10` → 0, `+0x11` → 1,
/// `+0x12` → 3, `+0x13` → 5, `+0x14` → 2, `+0x15` → 7, `+0x16` → 9.
pub const BODY_SPOTS: [usize; 7] = [0, 1, 3, 5, 2, 7, 9];

impl Segments {
    /// `EndRoboColorsFromLoadout` : la table du genre `kind`, les seuils (0 puis les sommes des
    /// s16 `+0x40`, `+0x3E` … `+0x34` de la fiche du corps, `steps` dans cet ordre), chaque
    /// compteur au milieu de son niveau.
    pub fn new(kind: i16, steps: [i32; 7], levels: &Levels) -> Self {
        let mut thresholds = [0; 8];
        for k in 0..7 {
            thresholds[k + 1] = thresholds[k] + steps[k];
        }
        let mut segments = Self {
            table: SegmentTable::of_kind(kind),
            thresholds,
            values: [0; 12],
        };
        let mid = |t: &[i32; 8], level: u8| {
            let n = (i32::from(level as i8) - 1).max(0) as usize;
            // `Div32Signed` : vers 0.
            (t[n] + t[n + 1]) / 2
        };
        for (k, &spot) in BODY_SPOTS.iter().enumerate() {
            segments.values[spot] = mid(&thresholds, levels.body[k]);
        }
        segments.values[6] = mid(&thresholds, levels.gun);
        segments.values[4] = mid(&thresholds, levels.bomb);
        segments.values[11] = mid(&thresholds, levels.pod);
        segments.values[8] = mid(&thresholds, levels.legs[0]);
        segments.values[10] = mid(&thresholds, levels.legs[1]);
        segments
    }

    /// `StatLevelFromThresholds` : 1 + le plus grand `i` (0 à 6) dont le seuil est plus petit
    /// que `value`, 1 si aucun.
    pub fn level(&self, value: i32) -> i32 {
        (0..7)
            .rev()
            .find(|&i| self.thresholds[i] < value)
            .map_or(1, |i| i as i32 + 1)
    }

    /// Le niveau du segment `seg`.
    pub fn level_of(&self, seg: u16) -> i32 {
        self.level(self.values[usize::from(seg)])
    }

    /// `SegmentsAllClean` : les 12 au niveau 1 au plus.
    pub fn all_clean(&self) -> bool {
        (0..12).all(|s| self.level(self.values[s]) <= 1)
    }

    /// `SegmentCounterToSave` : le niveau d'un segment pour la partie (le compteur de la
    /// partie sera le bas de ce niveau, `DirtLevelFloor`, à l'échelle de `cmn001`).
    pub fn save_level(&self, seg: usize) -> i32 {
        self.level(self.values[seg])
    }
}

/// Le rang d'un niveau pour le son d'un pas (`BrushZoomHandler`) : 1 → 0, 2 → 1, 3 → 2, 4 à
/// 7 → 3, sinon 0.
fn rub_rank(level: i32) -> u8 {
    match level {
        2 => 1,
        3 => 2,
        4..=7 => 3,
        _ => 0,
    }
}

/// Une tache est propre pour les éclats (`StatTierFromThresholds` = 0) : niveau 1.
fn clean(segments: &Segments, seg: u16) -> bool {
    segments.level_of(seg) <= 1
}

/// Ce qu'il faut savoir du corps pour l'établi (sa fiche `perform/body`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodySheet {
    /// Le genre de la table des segments (`+0x20`).
    pub kind: i16,
    /// Les s16 `+0x40`, `+0x3E` … `+0x34` (pas des seuils).
    pub steps: [i32; 7],
    /// La largeur et la hauteur du rectangle de chacun des 8 groupes de taches (`+0x64 + 4 g`,
    /// `+0x66 + 4 g`).
    pub sizes: [(i16, i16); 8],
}

/// Le groupe de chaque tache (`BrushScreenSetupCloths`) : 0, 1, 2, puis 3 et 5, 4 et 6, 7 et
/// 9, 8 et 10, 11.
pub const SPOT_GROUP: [usize; 12] = [0, 1, 2, 3, 4, 3, 4, 5, 6, 5, 6, 7];

/// Le rectangle de la fenêtre d'une tache (fx 20.12 : gauche, haut, droite, bas), centré en
/// (128, 96).
fn spot_rect((w, h): (i16, i16)) -> [i32; 4] {
    let (w, h) = (i32::from(w) / 2, i32::from(h) / 2);
    [
        (0x80 - w) << 12,
        (0x60 - h) << 12,
        (0x80 + w) << 12,
        (0x60 + h) << 12,
    ]
}

/// L'écran entier (la fenêtre de la vue d'ensemble).
const FULL: [i32; 4] = [0, 0, 0xFF000, 0xBF000];

/// La durée des glissements de la fenêtre (`BrushWindowStep`), en images.
const WINDOW_FRAMES: i32 = 15;

/// La fenêtre 0 du moteur A (`+0xB30` à `+0xB6C`) : elle glisse vers le rectangle de la tache
/// ou l'écran entier ; on ne frotte qu'à l'intérieur.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    /// `+0xB30` : 8 en cours, `0x400` vers une tache, `0x800` vers l'écran entier.
    pub flags: u32,
    /// La cible (`+0x294` : la tache ; `NONE` l'écran entier).
    pub target: u16,
    /// La transition (`+0xB34`) : lancée, son temps, départ et arrivée.
    pub active: bool,
    pub time: i32,
    pub from: [i32; 4],
    pub to: [i32; 4],
    /// Le rectangle courant (`+0xB60`).
    pub rect: [i32; 4],
    /// La fenêtre 0 rangée pour le matériel (`SetWin0A`, `0x020C84D8`, pixels : gauche, haut,
    /// droite, bas) : l'écran entier à l'ouverture, puis le rectangle à chaque pas.
    pub win0: [i32; 4],
}

/// `VEC_Lerp2D` sur une composante, chaque produit arrondi (comme `garage::top`).
fn lerp(a: i32, b: i32, w: i32) -> i32 {
    let product = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
    product(a, 0x1000 - w) + product(b, w)
}

impl Window {
    /// `0x020070E0` : vers la tache `target` (ou l'écran entier pour `NONE`) ; la transition
    /// partira au pas suivant.
    fn aim(&mut self, target: u16) {
        self.target = target;
        self.flags = if target == NONE { 0x800 } else { 0x400 } | 8;
        self.active = false;
        self.time = 0;
    }

    /// `BrushWindowStep` : lance la transition, ou la fait avancer.
    fn step(&mut self, rects: &[[i32; 4]; 12], frames: i32) {
        if self.flags & 8 == 0 || self.flags & 0xC00 == 0 {
            return;
        }
        if !self.active {
            let to = if self.flags & 0x400 != 0 {
                rects[usize::from(self.target)]
            } else {
                FULL
            };
            (self.active, self.time, self.from, self.to) = (true, 0, self.rect, to);
            return;
        }
        self.time += frames;
        let done = self.time >= WINDOW_FRAMES;
        let w = if done {
            0x1000
        } else {
            crate::ending::ease(self.time, WINDOW_FRAMES)
        };
        if done {
            (self.active, self.time) = (false, 0);
        }
        self.rect = std::array::from_fn(|k| lerp(self.from[k], self.to[k], w));
        self.win0 = self.rect.map(|v| v >> 12);
        if done {
            self.flags &= if self.flags & 0x400 != 0 {
                !0x408
            } else {
                !0x808
            };
        }
    }

    /// Le stylet `(x, y)` est-il dans le rectangle courant ?
    fn contains(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x << 12, y << 12);
        x >= self.rect[0] && x < self.rect[2] && y >= self.rect[1] && y < self.rect[3]
    }
}

/// Les places des sprites qui comptent pour le stylet : repos et montrée (fx 20.12)
/// `[CRA][code lu : tables 0x020AF43C, 0x020AF378, BrushScreen 0x0200AC84]`.
pub mod places {
    const fn p(x: i32, y: i32) -> (i32, i32) {
        (x << 12, y << 12)
    }
    /// Les 8 flèches du bord, dans l'ordre des sprites : haut-gauche, haut, haut-droite,
    /// gauche, droite, bas-gauche, bas, bas-droite.
    pub const ARROWS: [[(i32, i32); 2]; 8] = [
        [p(-32, -32), p(32, 32)],
        [p(128, -16), p(128, 16)],
        [p(288, -32), p(224, 32)],
        [p(-16, 96), p(16, 96)],
        [p(272, 96), p(240, 96)],
        [p(-32, 224), p(32, 160)],
        [p(128, 208), p(128, 176)],
        [p(288, 224), p(224, 160)],
    ];
    /// Les trois places des icônes de chiffon, main droite au Garage (option 0) puis gauche
    /// (option 5).
    pub const ICONS: [[[(i32, i32); 2]; 3]; 2] = [
        [
            [p(-16, -16), p(16, 16)],
            [p(-16, 16), p(16, 48)],
            [p(-16, 48), p(16, 80)],
        ],
        [
            [p(272, -16), p(240, 16)],
            [p(272, 16), p(240, 48)],
            [p(272, 48), p(240, 80)],
        ],
    ];
    /// La flèche du coin (sortie).
    pub const CORNER: [[(i32, i32); 2]; 2] =
        [[p(-16, 200), p(16, 176)], [p(272, 200), p(240, 176)]];
    /// Les départs de la main gauche, un peu à côté du repos (`0x0200AD08`, `0x0200B8A4`).
    pub const LEFT_CORNER: (i32, i32) = p(276, 200);
    pub const LEFT_ICONS: [(i32, i32); 3] = [p(276, -6), p(276, 35), p(276, 76)];
}

/// La voisine de chaque flèche (ordre des sprites) dans la table des voisines, et la commande
/// qu'elle donne (`BrushArrowTouched`).
const ARROW_NEIGHBOUR: [usize; 8] = [3, 2, 1, 4, 0, 5, 6, 7];

/// Les rectangles du stylet autour d'une flèche (fx, relatifs à sa place) : chaque diagonale
/// en a trois (`BrushArrowTouched`).
fn arrow_hit(k: usize, dx: i32, dy: i32) -> bool {
    const Q: i32 = 32 << 12;
    let inside = |r: [i32; 4]| dx >= r[0] && dx < r[2] && dy >= r[1] && dy < r[3];
    let ul = [-Q, -Q, 0, 0];
    let ur = [0, -Q, Q, 0];
    let dl = [-Q, 0, 0, Q];
    let dr = [0, 0, Q, Q];
    let horizontal = [-(64 << 12), -(16 << 12), 64 << 12, 16 << 12];
    let vertical = [-(16 << 12), -Q, 16 << 12, Q];
    match k {
        0 => inside(ul) || inside(ur) || inside(dl),
        2 => inside(ul) || inside(ur) || inside(dr),
        5 => inside(ul) || inside(dl) || inside(dr),
        7 => inside(ur) || inside(dl) || inside(dr),
        1 | 6 => inside(horizontal),
        _ => inside(vertical),
    }
}

/// Le rayon : quel segment est sous le stylet `(x, y)` (`BrushScreenDrawAndPickPart` : la
/// pièce touchée la plus proche, sa forme, son os, puis le premier segment de l'os ; `NONE` si
/// l'os n'en a pas) ; `None` si rien n'est touché.
pub trait Picker {
    /// La tache visée au point `(x, y)` de l'écran du bas, l'établi `polish` dans son état du
    /// dessin (après les touches du tour).
    fn pick(&mut self, polish: &Polish, x: i32, y: i32) -> Option<u16>;

    /// *Pose Robo* (G6, `GarageTouchPickRoboPart`) : l'os touché au point `(x, y)` et le point
    /// d'impact, le Robo `robo` vu par `cam` ; par défaut, rien.
    fn pick_pose(
        &mut self,
        _robo: &super::pose_robo::PoseRobo,
        _cam: &super::pose_edit::GestureCam,
        _x: i32,
        _y: i32,
    ) -> Option<(usize, [i32; 3])> {
        None
    }
}

/// Un chercheur qui ne touche jamais rien.
pub struct NoPick;

impl Picker for NoPick {
    fn pick(&mut self, _: &Polish, _: i32, _: i32) -> Option<u16> {
        None
    }
}

/// Les éclats (`+0x3014` à `+0x3024`, sprites `+0x148C`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sparkles {
    /// 0 aucun, 1 (tache ou Robo propre), 2 (tache qui vient d'être propre).
    pub kind: i32,
    pub timer: i32,
    pub due: i32,
    pub age: i32,
    /// Le prochain des 10 sprites (`+0x3014`).
    pub next: usize,
    /// Les 10 sprites posés (`0x0200B454`) : place (pixels), séquence d'animation tirée, et un
    /// numéro de pose (le dessin relance l'animation quand il change) ; `None` : cachés.
    pub sprites: [Option<Sparkle>; 10],
    pub serial: u32,
}

/// Un éclat posé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sparkle {
    pub x: i32,
    pub y: i32,
    pub sequence: u16,
    pub serial: u32,
}

/// L'image de la brosse selon l'écart du stylet à l'ancrage : ligne (vertical) × colonne
/// (horizontal), 5 × 5 ; `NONE` : la case voisine vers le centre (table `0x020AF3D8`).
const BRUSH_FRAMES: [[u16; 5]; 5] = [
    [16, N, 2, N, 4],
    [N, 15, 1, 3, N],
    [14, 13, 0, 5, 6],
    [N, 11, 9, 7, N],
    [12, N, 10, N, 8],
];

/// Le décalage de la brosse par rapport au stylet, pour chacune des 17 images (table
/// `0x020AF4BC`).
pub const BRUSH_OFFSETS: [(i32, i32); 17] = [
    (0, 0),
    (0, 4),
    (0, 8),
    (-4, 4),
    (-8, 8),
    (-4, 0),
    (-8, 0),
    (-4, -4),
    (-8, -8),
    (0, -4),
    (0, -8),
    (4, -4),
    (8, -8),
    (4, 0),
    (8, 0),
    (4, 4),
    (8, 8),
];

/// La brosse qui suit le stylet (sprite `+0x1CD4`, `+0x3028` à `+0x3040`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Brush {
    pub shown: bool,
    /// L'image (`+0x34` du sprite ; sa copie en VRAM, `BrushClothFrameSet`).
    pub frame: usize,
    pub anchor: (i32, i32),
    pub last: (i32, i32),
    pub counter: i32,
    /// La place (pixels).
    pub pos: (i32, i32),
    /// La palette de sa cellule (`BrushClothWearPalette` : l'usure du *Super* en dixièmes,
    /// 1 à 10) ; `None` : celle de la cellule chargée.
    pub palette: Option<u16>,
}

impl Brush {
    /// Montrée à la place du stylet, image 0 (`BrushZoomHandler`, premier tour dans la fenêtre).
    fn show(&mut self, at: (i32, i32)) {
        self.shown = true;
        self.anchor = at;
        self.last = at;
        self.frame = 0;
    }

    /// `0x0200AE24` : l'image selon l'écart à l'ancrage (au plus un changement tous les deux
    /// pas), puis `0x0200AD7C` : la place.
    fn follow(&mut self, (x, y): (i32, i32)) {
        let moved = |(ax, ay): (i32, i32)| (x - ax).pow(2) + (y - ay).pow(2) > 3;
        if moved(self.last) && moved(self.anchor) {
            // Une colonne (ou une ligne) d'après un écart, et le recul de l'ancrage au-delà de 15.
            let pick = |d: i32| -> (usize, i32) {
                let a = d.abs();
                if d < 1 {
                    match a {
                        16.. => (0, d + 15),
                        11..=15 => (0, 0),
                        6..=10 => (1, 0),
                        _ => (2, 0),
                    }
                } else {
                    match a {
                        16.. => (4, d - 15),
                        11..=15 => (4, 0),
                        6..=10 => (3, 0),
                        _ => (2, 0),
                    }
                }
            };
            let (mut col, shift_x) = pick(x - self.anchor.0);
            let (mut row, shift_y) = pick(y - self.anchor.1);
            let mut frame = BRUSH_FRAMES[row][col];
            if frame == N {
                if col == 0 || col == 4 {
                    row = if row < 2 { row + 1 } else { row - 1 };
                } else if row == 0 || row == 4 {
                    col = if col < 2 { col + 1 } else { col - 1 };
                }
                frame = BRUSH_FRAMES[row][col];
            }
            self.counter -= 1;
            if self.counter < 0 {
                self.counter = 0;
                if usize::from(frame) != self.frame {
                    self.frame = usize::from(frame);
                    self.last = (x, y);
                    self.counter = 1;
                }
            }
            self.anchor.0 += shift_x;
            self.anchor.1 += shift_y;
        }
        let (dx, dy) = BRUSH_OFFSETS[self.frame.min(16)];
        self.pos = (x + dx, y + dy);
    }
}

/// Le pivot d'un os sous le stylet (`BrushPartWiggle`, os du Robo `+0xB0`, `+0xB2` : angles
/// courants autour de X et de Y ; `+0x10C`, `+0x10E` : leurs bases, reprises au relâcher).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wiggle {
    pub x: u16,
    pub y: u16,
    pub base_x: u16,
    pub base_y: u16,
}

/// La pièce saisie (`BrushPartGrab`) : l'os, et la place du stylet de référence (`+0xC8`,
/// `+0xCC`), déplacée quand un angle atteint sa borne.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grab {
    pub bone: usize,
    pub x: i32,
    pub y: i32,
}

/// La pièce (et ses os) de chaque segment (`EndRoboInitSegmentJoints`) : l'os saisi est le
/// premier.
pub const SEGMENT_FIRST_JOINT: [usize; 12] = [3, 2, 13, 5, 6, 8, 9, 14, 15, 17, 18, 11];

/// Un angle de pivot qui suit un déplacement `d` du stylet depuis la référence : `base +
/// 16 d`, borné à `[−0x100, 0x100]` ; à la borne, la base devient la borne et la référence le
/// stylet (rend l'angle, et vrai si borné).
fn wiggle_angle(base: &mut u16, d: i32) -> (u16, bool) {
    let v = base.wrapping_add(((d * 0x10_0000) as u32 >> 16) as u16);
    if (0x101..=0x7FFF).contains(&v) {
        *base = 0x100;
        (0x100, true)
    } else if (0x8000..0xFF00).contains(&v) {
        *base = 0xFF00;
        (0xFF00, true)
    } else {
        (v, false)
    }
}

/// L'éclat du « All clean! » (`BrushGloss`, objet `+0x3214`) : le modèle
/// `model_hi/effect/coat/coat_gloss`, cinq barres en volume d'ombre qui balaient le Robo deux
/// fois (`BrushGlossStep`, `0x02054B90`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gloss {
    /// `+0x58` : 4 montré, 8 actif, `0x400` premier balayage, `0x800` second.
    pub flags: u32,
    /// `+0x5C` : la place de base (`GlbSetBaseTrans`).
    pub pos: [i32; 3],
    /// Le glissement en cours (`+0x98`) : son temps, en images.
    tween: Option<i32>,
}

impl Gloss {
    /// Montré.
    pub const SHOWN: u32 = 4;
    const ACTIVE: u32 = 8;
    const FIRST: u32 = 0x400;
    const SECOND: u32 = 0x800;
    /// Un balayage : de (7 ; 15 ; 0) à (−7 ; −2 ; 0) en 30 images, courbe douce.
    const FROM: [i32; 3] = [0x7000, 0xF000, 0];
    const TO: [i32; 3] = [-0x7000, -0x2000, 0];
    const FRAMES: i32 = 30;

    /// `BrushGlossStart(0x400)` (`0x02054C80`) : montré, actif, les deux balayages, en (50 ; 0 ;
    /// 0).
    fn start(&mut self) {
        *self = Self {
            flags: Self::SHOWN | Self::ACTIVE | Self::FIRST | Self::SECOND,
            pos: [0x32000, 0, 0],
            tween: None,
        };
    }

    /// `BrushGlossStep` : le balayage en cours avance (`0x020502D4`), ou commence s'il n'y en a
    /// pas ; la fin du premier passe au second, la fin du second cache l'éclat.
    fn step(&mut self, frames: i32) {
        if self.flags & Self::ACTIVE == 0 {
            return;
        }
        let phase = if self.flags & Self::FIRST != 0 {
            Self::FIRST
        } else if self.flags & Self::SECOND != 0 {
            Self::SECOND
        } else {
            return;
        };
        let Some(time) = self.tween.as_mut() else {
            self.tween = Some(0);
            return;
        };
        *time += frames;
        let mut w = crate::ending::ease(*time, Self::FRAMES);
        let done = *time >= Self::FRAMES;
        if done {
            self.tween = None;
            w = 0x1000;
        }
        // `VEC_Lerp3D` : chaque produit arrondi.
        let product = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
        self.pos =
            std::array::from_fn(|a| product(Self::FROM[a], 0x1000 - w) + product(Self::TO[a], w));
        if done {
            self.flags &= !phase;
            if phase == Self::SECOND {
                self.flags &= !(Self::ACTIVE | Self::SHOWN);
            }
        }
    }
}

/// Ce que l'établi rend à sa sortie (`BrushScreenResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Les nombres des chiffons *Normal*, *Super*, *Dirty*.
    pub counts: [i32; 3],
    /// L'usure du *Super* (mot de partie `+0x2E84`).
    pub wear: i32,
    /// Les taches touchées (à écrire dans les cases de saleté).
    pub touched: [bool; 12],
}

/// L'établi (`BrushScreen`).
#[derive(Clone, Debug)]
pub struct Polish {
    pub rules: Rules,
    pub segments: Segments,
    /// Ouvert depuis une liste de *Customize* (état 7) : la tache de départ (`+0x50`).
    pub start_spot: Option<u16>,
    /// `+0x48` : sortie demandée.
    pub exit_requested: bool,
    /// `+0x58`, `+0x5C` : entrées permises, compteur d'occupation.
    pub input_allowed: bool,
    pub busy: i32,
    /// L'horloge du tout propre est posée (`+0x78`, `ReadTickCounter` au relâcher qui finit le
    /// Robo, `BrushZoomHandler`) : le concours de nettoyage (12.5) en tire sa durée.
    pub clock_stopped: bool,
    /// `+0x64` : 1 vue d'ensemble, 2 gros plan.
    pub view_mode: i32,
    /// Le nombre de tours de `BrushScreenUpdate` (qui fait avancer la caméra, `ViewCamTweenUpdate`) ;
    /// pas un champ du jeu.
    pub updates: u32,
    /// `+0x68` : le toucher a passé son premier tour.
    pub rubbing: bool,
    /// `+0x84` : le *Super* est usé.
    pub super_worn: bool,
    /// `+0x88` : messages demandés (1 « All clean! », 2).
    pub messages: u32,
    /// `+0x8C` : taches touchées.
    pub touched: [bool; 12],
    /// `+0xBC`.
    pub flags: u32,
    /// `+0xC0`, `+0xC4`.
    pub cloth: usize,
    pub spot: u16,
    /// `+0xD8` : la place du stylet quand la tache est devenue propre.
    pub clean_at: (i32, i32),
    /// `+0xE0` à `+0xEC` : icônes, nombres des chiffons.
    pub icons: i32,
    pub counts: [i32; 3],
    /// `+0xFC` : les rectangles des 12 taches.
    pub rects: [[i32; 4]; 12],
    /// `+0x27C` : l'usure du *Super*.
    pub wear: i32,
    /// `+0x280` : l'appel différé de la sortie (son attente).
    pub delayed: Option<i32>,
    /// `+0x298` : la minuterie du message (`None` : 0x7FFF).
    pub message_timer: Option<i32>,
    /// Le message écrit dans la boîte du bas (`BrushMessageWrite` : 1 « All clean! », 2 le
    /// *Super* usé, 3 les deux) ; 0 : effacée.
    pub shown_message: u32,
    pub sparkles: Sparkles,
    pub window: Window,
    /// Les effets de fond du moteur A (la boîte du message).
    pub effects: BgEffects,
    /// La main au Garage (option 5 : gauche, les sprites à droite).
    pub left_hand: bool,
    /// Les sprites qui comptent pour le stylet et l'occupation : la flèche du coin (`+0x13B8`),
    /// les icônes (`+0xEC0`), les 8 flèches (`+0x1DB0`), la brosse montrée (`+0x1CD4`).
    pub corner: Sprite,
    pub icon_sprites: [Sprite; 3],
    pub arrows: [Sprite; 8],
    pub brush: Brush,
    pub gloss: Gloss,
    /// Le pivot des 20 os et la pièce saisie (`+0xD4`, drapeau 8).
    pub wiggle: [Wiggle; 20],
    pub grab: Option<Grab>,
    /// Le panneau du haut tel qu'il est montré : celui du gros plan (vrai) ou de la vue
    /// d'ensemble (`BrushScreenSetMode` range sa cellule, `0x0200B958`). Au Garage, celui du mode
    /// à la fin du dessin ; au concours, celui d'avant le rayon
    /// ([`super::brush_scene::BrushScene::draw`]) `[CRA][CONFIRMÉ EXP-067 G5 et EXP-073 B4 :
    /// captures]`.
    pub panel_zoom: bool,
}

/// Ce qu'un tour de l'établi a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    pub sounds: Vec<u8>,
    /// L'établi demande sa sortie (`BrushScreenUpdate` rend 1).
    pub exit: bool,
}

impl Polish {
    /// `BrushScreenOpen` (mode 1, le Garage) : chiffons lus dans la partie (`cloths` : les
    /// nombres des objets ITM04 à ITM06, puis l'usure du *Super*), table et compteurs des segments, puis
    /// la vue d'ensemble (sans son). `start` : la tache de départ (depuis une liste).
    pub fn open(
        rules: Rules,
        body: &BodySheet,
        levels: &Levels,
        (counts, wear): ([i32; 3], i32),
        start: Option<u16>,
        left_hand: bool,
        rand: &mut Rand,
    ) -> Self {
        let segments = Segments::new(body.kind, body.steps, levels);
        // `BrushScreenSetupCloths` : le *Normal* au moins 1 ; une icône par chiffon possédé.
        let counts = [counts[0].max(1), counts[1], counts[2]];
        let icons = 1 + i32::from(counts[1] > 0) + i32::from(counts[2] > 0);
        let mut polish = Self {
            rules,
            segments,
            start_spot: start,
            exit_requested: false,
            input_allowed: false,
            busy: 0,
            clock_stopped: false,
            view_mode: 2,
            updates: 0,
            rubbing: false,
            super_worn: false,
            messages: 0,
            touched: [false; 12],
            flags: 0,
            cloth: NORMAL,
            spot: NONE,
            clean_at: (0, 0),
            icons,
            counts,
            rects: std::array::from_fn(|s| spot_rect(body.sizes[SPOT_GROUP[s]])),
            wear,
            delayed: None,
            message_timer: None,
            shown_message: 0,
            sparkles: Sparkles::default(),
            // `0x0200725C` : le rectangle à l'écran entier ; `0x02006F4C` : WIN0 de même.
            window: Window {
                rect: FULL,
                win0: [0, 0, 0xFF, 0xBF],
                ..Window::default()
            },
            effects: BgEffects::default(),
            left_hand,
            corner: Sprite::default(),
            icon_sprites: [Sprite::default(); 3],
            arrows: [Sprite::default(); 8],
            brush: Brush::default(),
            gloss: Gloss::default(),
            wiggle: [Wiggle::default(); 20],
            grab: None,
            panel_zoom: false,
        };
        let hand = usize::from(left_hand);
        polish.corner.pos = places::CORNER[hand][0];
        polish.corner.cell = 8;
        for (k, s) in polish.icon_sprites.iter_mut().enumerate() {
            s.pos = places::ICONS[hand][k][0];
        }
        if left_hand {
            polish.corner.pos = places::LEFT_CORNER;
            for (s, at) in polish.icon_sprites.iter_mut().zip(places::LEFT_ICONS) {
                s.pos = at;
            }
        }
        for (k, s) in polish.arrows.iter_mut().enumerate() {
            s.pos = places::ARROWS[k][0];
        }
        polish.set_mode(1, NONE, false, false, rand);
        polish
    }

    /// La tache où mène la flèche du bord n° `arrow` (ordre des sprites) depuis `spot`, ou
    /// [`NONE`].
    pub fn neighbour(&self, spot: usize, arrow: usize) -> u16 {
        self.segments.table.neighbours[spot][ARROW_NEIGHBOUR[arrow]]
    }

    /// Le gestionnaire du gros plan est-il en place (`+0x60`) ?
    pub fn zoomed(&self) -> bool {
        self.view_mode == 2
    }

    /// `BrushBusyInc`, `BrushBusyDec`.
    pub(super) fn busy_inc(&mut self) {
        self.busy += 1;
        self.input_allowed = false;
    }

    pub(super) fn busy_dec(&mut self) {
        self.busy -= 1;
        if self.busy < 1 {
            self.busy = 0;
            self.input_allowed = true;
        }
    }

    /// `BrushSparklesStart(1 ou 2)` : l'échéance tirée au hasard ; un autre genre : arrêt.
    fn sparkles_start(&mut self, kind: i32, rand: &mut Rand) {
        match kind {
            1 => {
                self.sparkles.kind = 1;
                self.sparkles.timer = 0;
                self.sparkles.due = i32::from(rand.draw(0x1E)) + 10;
                self.sparkles.age = 0;
            }
            2 => {
                self.sparkles.kind = 2;
                self.sparkles.timer = 0;
                self.sparkles.due = i32::from(rand.draw(0x14)) + 6;
                self.sparkles.age = 0;
            }
            _ => self.sparkles_stop(),
        }
    }

    /// `BrushSparklesStop` : arrêtés, tous cachés.
    fn sparkles_stop(&mut self) {
        self.sparkles.kind = 0;
        self.sparkles_hide();
    }

    /// `0x0200B454(0)` : les 10 éclats cachés.
    fn sparkles_hide(&mut self) {
        self.sparkles.sprites = [None; 10];
    }

    /// Un éclat posé en `(x, y)` (`0x0200B454(1)`) : sa séquence d'animation tirée au hasard.
    fn sparkle_place(&mut self, (x, y): (i32, i32), rand: &mut Rand) {
        let sequence = rand.draw(9);
        self.sparkles.serial += 1;
        self.sparkles.sprites[self.sparkles.next] = Some(Sparkle {
            x,
            y,
            sequence,
            serial: self.sparkles.serial,
        });
        self.sparkles.next = (self.sparkles.next + 1) % 10;
    }

    /// Un glissement de sprite lancé (`SpriteObjStartEffect`).
    fn slide(sprite: &mut Sprite, effect: u32) {
        sprite.flags = effect | bits::SHOWN | bits::EFFECT;
        sprite.tween = Default::default();
    }

    /// `BrushScreenSetMode(mode, tache, son 0x22, son demandé)`.
    fn set_mode(
        &mut self,
        mode: i32,
        spot: u16,
        all_clean_sound: bool,
        sound: bool,
        rand: &mut Rand,
    ) -> Vec<u8> {
        let mut sounds = Vec::new();
        if self.view_mode == mode {
            return sounds;
        }
        if mode == 1 {
            self.view_mode = 1;
            self.spot = NONE;
            // `0x020FD38C` : les os de genre impair (`HiRoboJoint + 0`, bit 1 ;
            // `EndRoboInitJointTree`) reviennent à la pose, pivots et bases à 0 ; les os 4, 11,
            // 12 et 13 (genre 0) gardent le leur.
            for (k, w) in self.wiggle.iter_mut().enumerate() {
                if !matches!(k, 4 | 11 | 12 | 13) {
                    *w = Wiggle::default();
                }
            }
            self.window.aim(NONE);
            // La flèche du coin entre : une occupation, rendue à la fin du glissement.
            Self::slide(&mut self.corner, bits::IN);
            self.busy_inc();
            for (k, s) in self.icon_sprites.iter_mut().enumerate() {
                if (k as i32) < self.icons {
                    Self::slide(s, bits::IN);
                } else {
                    s.flags = 0;
                }
            }
            for s in &mut self.arrows {
                Self::slide(s, bits::OUT);
            }
            self.sparkles_hide();
            if sound {
                sounds.push(if all_clean_sound {
                    sounds::ALL_CLEAN
                } else {
                    sounds::BACK
                });
            }
            if self.segments.all_clean() {
                self.sparkles_start(1, rand);
            } else {
                self.sparkles_stop();
            }
        } else {
            self.view_mode = 2;
            self.spot = spot;
            Self::slide(&mut self.corner, bits::OUT);
            self.busy_inc();
            for (k, s) in self.icon_sprites.iter_mut().enumerate() {
                if (k as i32) < self.icons {
                    Self::slide(s, bits::OUT);
                } else {
                    s.flags = 0;
                }
            }
            for s in &mut self.arrows {
                Self::slide(s, bits::IN);
            }
            if sound {
                sounds.push(sounds::SPOT);
            }
            if clean(&self.segments, spot) {
                self.sparkles_start(1, rand);
            } else {
                self.sparkles_stop();
            }
            // Le message affiché (sa minuterie en cours) : minuterie arrêtée, message oublié,
            // texte effacé et **BG3 (la boîte) éteint d'un coup** (`SetViewFlagBit4(… & ~8)`).
            if self.message_timer.is_some() {
                self.message_timer = None;
                self.messages = 0;
                self.shown_message = 0;
                self.effects.shown[3] = Some(false);
            }
        }
        sounds
    }

    /// `BrushSpotFrame` : la fenêtre vers la tache (la caméra est au client) ; faux pour
    /// `NONE`.
    fn frame(&mut self, seg: u16) -> bool {
        if seg == NONE {
            return false;
        }
        self.window.aim(seg);
        true
    }

    /// Le tour de l'établi (`BrushScreenUpdate`, appelé par l'état 6 ou 7 du Garage quand il
    /// est prêt). `delta` : le déplacement du stylet entre ses deux relevés (`TouchDeltaX`,
    /// `TouchDeltaY`).
    pub fn update(
        &mut self,
        pad: &Pad,
        touch: Touch,
        delta: (i32, i32),
        frames: i32,
        rand: &mut Rand,
    ) -> Tour {
        let mut tour = Tour::default();
        self.updates = self.updates.wrapping_add(1);
        // 1. Le rayon n'est demandé que par ce tour.
        self.flags &= !flags::PICK;
        // 2. L'appel différé (la sortie).
        if let Some(wait) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                self.delayed = None;
                self.exit_requested = true;
                self.busy_dec();
            }
        }
        // 3. Le stylet a-t-il bougé ? (`BrushStylusMoved`).
        let (dx, dy) = delta;
        let moved = dx != -1 && dy != -1 && dx * dx + dy * dy > self.rules.move_threshold.pow(2);
        // 4. Les effets de fond, la fenêtre, la boîte du message (`BrushBgStep`).
        self.effects.step(frames);
        let rects = self.rects;
        self.window.step(&rects, frames);
        if self.effects.state(8) == fx::OPENED {
            self.shown_message = self.messages;
            self.message_timer = Some(60);
        }
        if let Some(t) = self.message_timer.as_mut() {
            *t -= 1;
            if *t < 0 {
                self.message_timer = None;
                self.effects.open(fx::CLOSE, 10, 8);
                self.messages = 0;
                self.shown_message = 0;
            }
        }
        // 5. Les sprites (`BrushSpritesStep`) : icônes, flèches, flèche du coin (sa fin rend
        //    l'occupation), éclats.
        let hand = usize::from(self.left_hand);
        for (k, s) in self.icon_sprites.iter_mut().enumerate() {
            let [rest, shown] = places::ICONS[hand][k];
            s.slide(rest, shown, frames);
        }
        for (k, s) in self.arrows.iter_mut().enumerate() {
            let [rest, shown] = places::ARROWS[k];
            s.slide(rest, shown, frames);
        }
        let [rest, shown] = places::CORNER[hand];
        if self.corner.slide(rest, shown, frames) == Step::Done {
            self.busy_dec();
        }
        // La pulsation de la flèche pressée (`SpriteTweenStepScalePulse`).
        self.corner.pulse_step(frames);
        self.sparkles_step(rand);
        // L'éclat du « All clean! » (`BrushGlossStep`), avant la caméra.
        self.gloss.step(frames);
        // 6. Les touches, si permises (`BrushHandlerRun`).
        if self.input_allowed {
            if !touch.down {
                self.brush.shown = false;
            }
            if self.view_mode == 2 {
                self.zoom_handler(pad, touch, moved, rand, &mut tour);
            } else {
                self.overview_handler(pad, touch, rand, &mut tour);
            }
        }
        tour.exit = self.exit_requested;
        tour
    }

    /// Le dessin de chaque tour du Garage en état 6 ou 7 (`BrushScreenDrawAndPickPart`) : le
    /// rayon si le tour l'a demandé (en vue d'ensemble seulement, `BrushPickApply`), puis
    /// l'appel de départ (`BrushOpenOnSpot` : le gros plan direct sur la tache de la liste).
    /// Rend les sons.
    pub fn draw(&mut self, touch: Touch, rand: &mut Rand, picker: &mut dyn Picker) -> Vec<u8> {
        let mut sounds = Vec::new();
        // `BrushPickApply` baisse le drapeau dès que le rayon est lancé, qu'il touche ou non.
        if self.flags & flags::PICK != 0 {
            self.flags &= !flags::PICK;
            if let Some(seg) = picker.pick(self, touch.x, touch.y)
                && self.spot == NONE
                && self.frame(seg)
            {
                sounds.extend(self.set_mode(2, seg, false, true, rand));
            }
        }
        if let Some(start) = self.start_spot.take() {
            let r = self.segments.table.replacement[usize::from(start)];
            let seg = if r == NONE { start } else { r };
            self.view_mode = 1;
            self.frame(seg);
            sounds.extend(self.set_mode(2, seg, false, false, rand));
            self.busy_dec();
        }
        self.panel_zoom = self.view_mode == 2;
        sounds
    }

    /// Les éclats de `BrushSpritesStep` : à leur échéance, `RandNext(2) + 1` éclats posés au
    /// hasard autour du centre (`RandNext(128)` en x et en y).
    fn sparkles_step(&mut self, rand: &mut Rand) {
        let kind = self.sparkles.kind;
        if kind != 1 && kind != 2 {
            return;
        }
        if kind == 2 {
            self.sparkles.age += 1;
            if self.sparkles.age > 60 {
                self.sparkles_start(1, rand);
                return;
            }
        }
        self.sparkles.timer += 1;
        if self.sparkles.due < self.sparkles.timer {
            // Le cadre : la fenêtre 0 (`0x0203C054`), moins 16, au plus 128.
            let [x0, y0, x1, y1] = self.window.win0;
            let w = (x1 - x0 - 0x10).min(0x80);
            let h = (y1 - y0 - 0x10).min(0x80);
            let n = rand.draw(2);
            for _ in 0..=n {
                let x = i32::from(rand.draw(w as u32)) - w / 2 + 0x80;
                let y = i32::from(rand.draw(h as u32)) - h / 2 + 0x60;
                self.sparkles.timer = 0;
                if self.sparkles.kind == 1 {
                    self.sparkles.due = i32::from(rand.draw(0x1E)) + 10;
                } else if self.sparkles.kind == 2 {
                    self.sparkles.due = i32::from(rand.draw(0x14)) + 6;
                }
                self.sparkle_place((x, y), rand);
            }
        }
    }

    /// La sortie (`BrushOverviewCommand(0x7D)`) : appel différé de 10 tours, son 8.
    fn request_exit(&mut self, tour: &mut Tour) {
        // La flèche pressée (`0x0200AC20(9)`) et sa pulsation.
        self.corner.cell = 9;
        self.corner.pulse = Some(None);
        self.delayed = Some(10);
        self.busy_inc();
        tour.sounds.push(sounds::BACK);
    }

    /// Le gestionnaire de la vue d'ensemble (`BrushOverviewHandler`).
    fn overview_handler(&mut self, pad: &Pad, touch: Touch, rand: &mut Rand, tour: &mut Tour) {
        // 1. La flèche du coin touchée (posée à ce tour, ± 12 autour de sa place).
        if touch.pressed() && self.corner.shown() && near(self.corner.pos, touch, 12) {
            self.request_exit(tour);
            return;
        }
        // 2. Une icône de chiffon : les icônes montrées prennent les places dans l'ordre.
        if touch.down {
            let mut place = 0;
            for k in 0..3 {
                if self.counts[k] < 1 {
                    continue;
                }
                let pos = self.icon_sprites[place].pos;
                place += 1;
                if near(pos, touch, 12) {
                    if touch.pressed() && self.cloth != k {
                        self.cloth = k;
                        // `BrushClothLoad` : la cellule rechargée ; le *Super*, la palette de
                        // son usure.
                        self.brush.palette = None;
                        if k == SUPER {
                            self.wear_palette();
                        }
                        tour.sounds.push(sounds::CLOTH);
                    }
                    return;
                }
            }
        }
        // 3. B (la sortie) ou A (la tache par défaut : la poitrine, os 2), sans stylet.
        if !touch.down {
            if pad.pressed & keys::B != 0 {
                self.request_exit(tour);
                return;
            }
            if pad.pressed & keys::A != 0 {
                let seg = self.segments.table.bones[2][0];
                if self.frame(seg) {
                    tour.sounds.extend(self.set_mode(2, seg, false, true, rand));
                }
                return;
            }
        }
        // 4. Le stylet posé : le rayon au dessin.
        if touch.down {
            self.flags |= flags::PICK;
        }
    }

    /// Le gestionnaire du gros plan (`BrushZoomHandler`).
    fn zoom_handler(
        &mut self,
        pad: &Pad,
        touch: Touch,
        moved: bool,
        rand: &mut Rand,
        tour: &mut Tour,
    ) {
        // 1. Une flèche du bord touchée (posée à ce tour).
        if touch.pressed() {
            let hit = self.arrows.iter().enumerate().find(|(k, s)| {
                s.flags & bits::SHOWN != 0
                    && arrow_hit(*k, (touch.x << 12) - s.pos.0, (touch.y << 12) - s.pos.1)
            });
            if let Some((k, _)) = hit {
                self.go_to(ARROW_NEIGHBOUR[k], rand, tour);
                return;
            }
        }
        // 2. Le stylet (`BrushTouchInWindow`).
        let released = touch.was_down && !touch.down;
        let mut handled = true;
        if released {
            self.release(rand, tour);
        } else if touch.down && self.window.contains(touch.x, touch.y) {
            if !self.brush.shown {
                self.brush.show((touch.x, touch.y));
            }
            if !moved {
                self.rubbing = false;
            } else if !self.rubbing {
                self.rubbing = true;
            } else {
                self.rub_step((touch.x, touch.y));
                let level = self.segments.level_of(self.spot);
                tour.sounds.push(sounds::RUB + rub_rank(level));
                self.rubbing = true;
            }
        } else if touch.down {
            self.rubbing = false;
            self.brush.shown = false;
            self.release_part();
        } else {
            handled = false;
        }
        // 3. Sans stylet : la croix (`BrushZoomCommand`) ; sinon (ou si elle n'a rien fait), la
        //    brosse suit le stylet.
        let commanded = !handled && !touch.down && self.zoom_pad(pad, rand, tour);
        if !commanded {
            if self.brush.shown {
                self.brush.follow((touch.x, touch.y));
            }
            self.wiggle_step(touch);
        }
    }

    /// Le stylet relâché : la propreté, l'usure du *Super*, puis le retour à la vue d'ensemble
    /// s'il y a lieu.
    fn release(&mut self, rand: &mut Rand, tour: &mut Tour) {
        let mut all_clean = false;
        let mut worn = false;
        if self.flags & flags::ALL_CLEAN == 0 {
            if self.flags & flags::SPOT_CLEAN != 0 {
                self.sparkles_start(2, rand);
                self.flags &= !flags::SPOT_CLEAN;
            }
        } else {
            // Un éclat à la place du stylet, le message « All clean! ».
            self.sparkle_place(self.clean_at, rand);
            self.flags &= !flags::ALL_CLEAN;
            self.clock_stopped = true;
            self.messages |= 1;
            self.gloss.start();
            all_clean = true;
        }
        if self.super_worn {
            self.wear = 0;
            self.brush.palette = Some(1);
            if self.counts[DIRTY] < 1 {
                self.icons += 1;
            }
            self.counts[DIRTY] = (self.counts[DIRTY] + 1).min(99);
            self.counts[SUPER] -= 1;
            if self.counts[SUPER] < 1 {
                self.counts[SUPER] = 0;
                self.cloth = NORMAL;
                self.brush.palette = None;
                self.icons -= 1;
            }
            self.super_worn = false;
            self.messages |= 2;
            worn = true;
        }
        if all_clean || worn {
            self.effects.open(fx::OPEN, 10, 8);
            tour.sounds
                .extend(self.set_mode(1, NONE, all_clean, true, rand));
        }
        self.rubbing = false;
        self.brush.shown = false;
        self.release_part();
    }

    /// Un pas de frottement sur la tache (`BrushRubStep`, `BrushRubSpot`).
    fn rub_step(&mut self, at: (i32, i32)) {
        let Some(bone) = self.segments.table.bone_of(self.spot) else {
            return;
        };
        let q = self.rules.amounts[self.cloth];
        let mut served = false;
        if q < 0 {
            let mut stays_clean = true;
            let mut changed = false;
            for seg in self.segments.table.bones[bone] {
                if seg == NONE {
                    continue;
                }
                let s = usize::from(seg);
                let before = self.segments.values[s];
                if before > 0 {
                    let after = (before + q).max(0);
                    self.segments.values[s] = after;
                    served = true;
                    if self.segments.level(after) > 1 {
                        stays_clean = false;
                    }
                    if self.segments.level(after) != self.segments.level(before) {
                        changed = true;
                    }
                    self.touched[s] = true;
                }
            }
            if stays_clean {
                if !self.segments.all_clean() {
                    self.flags |= flags::SPOT_CLEAN;
                    self.clean_at = at;
                } else if changed {
                    self.flags |= flags::ALL_CLEAN;
                    self.clean_at = at;
                }
            }
        } else {
            for seg in self.segments.table.bones[bone] {
                if seg == NONE {
                    continue;
                }
                let s = usize::from(seg);
                let before = self.segments.values[s];
                let level = self.segments.level(before);
                if level < 4 {
                    served = true;
                    let mut after = before + q;
                    if self.segments.level(after) > 4 {
                        let t = &self.segments.thresholds;
                        after = (t[3] + t[4]) / 2;
                    }
                    self.segments.values[s] = after;
                    if level > 1 {
                        self.sparkles_stop();
                    }
                    self.touched[s] = true;
                }
            }
        }
        if served && self.cloth == SUPER {
            self.wear += 1;
            if self.rules.super_life < self.wear {
                self.wear = self.rules.super_life;
                self.super_worn = true;
            }
            self.wear_palette();
        }
        // `BrushPartGrab` : la pièce de la tache saisie, si elle ne l'est pas.
        if self.flags & flags::GRABBED == 0 {
            self.flags |= flags::GRABBED;
            let seg = self.segments.table.bones[SEGMENT_FIRST_JOINT[usize::from(self.spot)]][0];
            let bone = SEGMENT_FIRST_JOINT[usize::from(if seg == NONE { self.spot } else { seg })];
            self.grab = Some(Grab {
                bone,
                x: at.0,
                y: at.1,
            });
        }
    }

    /// `BrushPartRelease` : la pièce relâchée, ses angles courants deviennent ses bases.
    fn release_part(&mut self) {
        if self.flags & flags::GRABBED != 0 {
            self.flags &= !flags::GRABBED;
            if let Some(g) = self.grab.take() {
                let w = &mut self.wiggle[g.bone];
                w.base_x = w.x;
                w.base_y = w.y;
            }
        }
    }

    /// `BrushPartWiggle` : la pièce saisie pivote avec le glissement du stylet (au-delà de 2
    /// pixels), autour de Y (horizontal) puis de X (vertical).
    fn wiggle_step(&mut self, touch: Touch) {
        let Some(g) = self.grab.as_mut() else { return };
        if self.flags & flags::GRABBED == 0 {
            return;
        }
        let w = &mut self.wiggle[g.bone];
        let dx = touch.x - g.x;
        if !(-2..=2).contains(&dx) {
            let (v, bounded) = wiggle_angle(&mut w.base_y, dx);
            if bounded {
                g.x = touch.x;
            }
            w.y = v;
        }
        let dy = touch.y - g.y;
        if !(-2..=2).contains(&dy) {
            let (v, bounded) = wiggle_angle(&mut w.base_x, dy);
            if bounded {
                g.y = touch.y;
            }
            w.x = v;
        }
    }

    /// `BrushClothWearPalette(usure × 10 / vie)` : rien pour 0 ou plus de 10.
    fn wear_palette(&mut self) {
        let v = self.wear * 10 / self.rules.super_life.max(1);
        if (1..=10).contains(&v) {
            self.brush.palette = Some(v as u16);
        }
    }

    /// Vers la voisine n° `dir` de la tache (`BrushZoomCommand` d'une direction).
    fn go_to(&mut self, dir: usize, rand: &mut Rand, tour: &mut Tour) -> bool {
        let target = self.segments.table.neighbours[usize::from(self.spot)][dir];
        if !self.frame(target) {
            return false;
        }
        self.spot = target;
        self.flags &= !2;
        self.sparkles_hide();
        tour.sounds.push(sounds::SPOT);
        if clean(&self.segments, target) {
            self.sparkles_start(1, rand);
        } else {
            self.sparkles_stop();
        }
        true
    }

    /// La croix du gros plan (`BrushZoomCommand(0x7B)`) : 8 directions (les diagonales
    /// d'abord), puis B ou L.
    fn zoom_pad(&mut self, pad: &Pad, rand: &mut Rand, tour: &mut Tour) -> bool {
        let p = pad.pressed;
        let (r, u, l, d) = (
            p & keys::RIGHT != 0,
            p & keys::UP != 0,
            p & keys::LEFT != 0,
            p & keys::DOWN != 0,
        );
        let dir = if r && u {
            Some(1)
        } else if u && l {
            Some(3)
        } else if l && d {
            Some(5)
        } else if d && r {
            Some(7)
        } else if r {
            Some(0)
        } else if u {
            Some(2)
        } else if l {
            Some(4)
        } else if d {
            Some(6)
        } else {
            None
        };
        if let Some(dir) = dir {
            self.go_to(dir, rand, tour)
        } else if p & (keys::B | keys::L) != 0 {
            tour.sounds
                .extend(self.set_mode(1, NONE, false, true, rand));
            true
        } else {
            false
        }
    }

    /// Ce que l'établi rend (`BrushScreenResult`).
    pub fn outcome(&self) -> Outcome {
        Outcome {
            counts: self.counts,
            wear: self.wear,
            touched: self.touched,
        }
    }
}

/// Le stylet est-il à ± `r` pixels de la place `pos` (fx) ?
fn near(pos: (i32, i32), touch: Touch, r: i32) -> bool {
    let (dx, dy) = ((touch.x << 12) - pos.0, (touch.y << 12) - pos.1);
    let r = r << 12;
    dx >= -r && dx < r && dy >= -r && dy < r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp07() -> Segments {
        Segments::new(
            0,
            [50; 7],
            &Levels {
                body: [2; 7],
                gun: 1,
                bomb: 1,
                pod: 1,
                legs: [1, 1],
            },
        )
    }

    #[test]
    fn levels_follow_the_thresholds() {
        let s = sp07();
        assert_eq!(s.thresholds, [0, 50, 100, 150, 200, 250, 300, 350]);
        // Relevé : 75 au niveau 2, 25 au niveau 1 ; 151, premier niveau 4.
        assert_eq!(s.values, [75, 75, 75, 75, 25, 75, 25, 75, 25, 75, 25, 25]);
        assert_eq!(
            (
                s.level(0),
                s.level(50),
                s.level(51),
                s.level(150),
                s.level(151)
            ),
            (1, 1, 2, 3, 4)
        );
    }

    /// Repasser en gros plan pendant que « All clean! » est affiché éteint la boîte (BG3) d'un
    /// coup : sinon elle restait ouverte, vide (rapport du développeur, 2026-11-29).
    #[test]
    fn zooming_while_the_message_shows_hides_its_box() {
        let mut rand = Rand::from_seed(0);
        let levels = Levels {
            body: [1; 7],
            gun: 1,
            bomb: 1,
            pod: 1,
            legs: [1, 1],
        };
        let sheet = BodySheet {
            kind: 0,
            steps: [50; 7],
            sizes: [(128, 128); 8],
        };
        let rules = Rules {
            move_threshold: 3,
            super_life: 350,
            amounts: [-2, -6, 1],
        };
        let mut p = Polish::open(
            rules,
            &sheet,
            &levels,
            ([1, 0, 0], 0),
            None,
            false,
            &mut rand,
        );
        assert_eq!(p.view_mode, 1);
        p.messages = 1;
        p.shown_message = 1;
        p.message_timer = Some(30);
        p.effects.shown[3] = Some(true);
        p.set_mode(2, 11, false, true, &mut rand);
        assert_eq!(p.message_timer, None);
        assert_eq!(p.shown_message, 0);
        assert_eq!(p.effects.shown[3], Some(false), "la boîte éteinte");
    }

    #[test]
    fn the_kind_0_neighbours_match_the_relevé() {
        // Lignes J de garage.log (G5 a) : la tache 1 → droite 3, haut 0.
        let t = SegmentTable::of_kind(0);
        assert_eq!(t.neighbours[1], [3, 3, 0, 5, 5, 6, 2, 4]);
        assert_eq!(t.bone_of(4), Some(6));
        assert_eq!(SegmentTable::of_kind(2).bones[13], [2, 7, 9, NONE, NONE]);
    }
}
