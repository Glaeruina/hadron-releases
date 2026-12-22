//! Le HUD de combat en sprites de la DS, comme le jeu le compose (Phase 9, EXP-040,
//! [hud.md](../../../docs/re/systems/hud.md)) : pour l'instant l'écran du haut, avec les
//! étiquettes « P1 / P2 + PV » qui suivent les Robos et le « START Back » qui clignote.
//!
//! Image : l'OAM est un tableau de 128 cases ; chaque case décrit un petit autocollant (un OBJ :
//! où le coller, quelle image, quelle palette). À chaque tour, le jeu vide sa part du tableau
//! puis y recolle, dans l'ordre, les cellules du HUD (une cellule = quelques autocollants).
//! Ici, on refait ce collage ; le moteur 2D (`hadron_raster::engine2d`) dessine ensuite le
//! tableau, exactement comme la console.

use hadron_formats::{Cell, CellBank};

use crate::banner::Banners;
use hadron_fx::view::{Viewport, world_to_screen};
use hadron_fx::{Fx32, Vec3};

/// La part de l'OAM du haut que le HUD remplit : 86 cases à partir de la case 40
/// (`0x0209DB04(H, 0x28, 0x56, …)`) `[CRA][code lu, CONFIRMÉ 15 relevés]`.
pub const TOP_FIRST: usize = 40;
pub const TOP_COUNT: usize = 86;

/// Une case vide : seul l'attribut 0 est réécrit, à `0x00C0` (y = 192, sous l'écran) ; les deux
/// autres gardent ce qu'il y avait `[CRA][CONFIRMÉ relevé]`.
pub const HIDDEN: u16 = 0x00C0;

/// L'OAM d'un moteur (128 cases de 4 mots : attributs 0, 1, 2, et un mot des paramètres
/// affines), et la part que le HUD remplit en ce moment.
#[derive(Clone, Debug)]
pub struct Oam {
    pub entries: [[u16; 4]; 128],
    next: usize,
    end: usize,
    /// Le prochain groupe affine libre de ce tour (`AffineGroupAdd`).
    groups: usize,
}

impl Default for Oam {
    /// Toutes les cases cachées ; le groupe affine 0 à l'identité (256, 0, 0, 256), celui de
    /// « START Back » `[CRA][CONFIRMÉ relevé]`.
    fn default() -> Self {
        let mut entries = [[HIDDEN, 0, 0, 0]; 128];
        entries[0][3] = 0x100;
        entries[3][3] = 0x100;
        Self {
            entries,
            next: 0,
            end: 0,
            groups: 0,
        }
    }
}

/// `ScrollBarThumbCalc` : la barre de défilement d'une liste de `count` lignes dont `visible`
/// se voient depuis `top`, sur `length` pixels : son échelle verticale (la part visible, 20.12)
/// et sa place (un pixel plus haut si elle toucherait le bas) ; toute la longueur si tout se voit
/// `[CRA][CONFIRMÉ EXP-067]` (Notes, Items).
pub fn scroll_thumb(count: i32, visible: i32, top: i32, length: i32) -> (i32, i32) {
    if visible >= count {
        return (0x1000, 0);
    }
    let scale = hadron_fx::Fx32::from_raw(visible << 12)
        .div(hadron_fx::Fx32::from_raw(count << 12))
        .raw();
    let mut pos = top * length / count;
    if length - 1 <= pos + ((length * scale) >> 12) {
        pos -= 1;
    }
    (scale, pos)
}

/// Le nombre de groupes affines d'une OAM (32, de 4 mots chacun, rangés dans le 4ᵉ mot des
/// cases) `[DS][SOURCE GBATEK]`.
const GROUPS: usize = 32;

/// Le numéro rendu par `AffineGroupAdd` quand il n'y a plus de groupe libre.
pub const NO_GROUP: usize = 0xFFFE;

/// Les deux matrices 2 × 2 d'une rotation et de deux échelles (`AffineMatrices`,
/// `0x0203343C`) `[CRA][code lu, CONFIRMÉ EXP-042 par les groupes relevés]` :
/// 1. la rotation `R = [cos, sin, −sin, cos]`, lue dans la table à l'indice `rotation >> 4` ;
/// 2. la **directe** : la première ligne de `R` × `sx`, la seconde × `sy` (chaque produit
///    `>> 12`, vers le bas), qui place les OBJ ;
/// 3. l'**inverse** : pareil avec `FX_Inv(sx)` et `FX_Inv(sy)`, que la puce lit dans l'OAM ;
///
/// chaque terme borné à [−0x80000 ; 0x7FFFF] ; une échelle nulle compte pour `0x21`.
/// Rendu : (inverse, directe).
pub fn affine_matrices(rotation: u16, scale_x: i32, scale_y: i32) -> ([i32; 4], [i32; 4]) {
    let angle = hadron_fx::Angle::from_raw(rotation);
    let (sin, cos) = (angle.sin().raw(), angle.cos().raw());
    let rot = [cos, sin, -sin, cos];
    let nonzero = |s: i32| if s == 0 { 0x21 } else { s };
    let (sx, sy) = (nonzero(scale_x), nonzero(scale_y));
    // `0x02068A0C` : les deux termes de la ligne 1 × x, ceux de la ligne 2 × y ; puis les bornes
    // (`0x02033560`).
    let scaled = |x: i32, y: i32| {
        let f = |m: i32, s: i32| ((i64::from(m) * i64::from(s)) >> 12) as i32;
        [f(rot[0], x), f(rot[1], x), f(rot[2], y), f(rot[3], y)].map(|v| v.clamp(-0x80000, 0x7FFFF))
    };
    let inv = |s: i32| hadron_fx::Fx32::from_raw(s).inv().raw();
    (scaled(inv(sx), inv(sy)), scaled(sx, sy))
}

impl Oam {
    /// Ouvre la part `first .. first + count` : le collage repart de `first`, et les groupes
    /// affines du groupe 0.
    pub fn begin(&mut self, first: usize, count: usize) {
        self.begin_groups(first, count, 0);
    }

    /// Comme [`Oam::begin`], les groupes affines donnés à partir du n° `first_group` (le menu de
    /// la carte : 4, EXP-065).
    pub fn begin_groups(&mut self, first: usize, count: usize, first_group: usize) {
        self.next = first;
        self.end = (first + count).min(128);
        self.groups = first_group;
    }

    /// Range la matrice `m` (fx32) dans le prochain groupe affine libre et rend son numéro
    /// (`AffineGroupAdd`, `0x0209D95C`) : `PA, PB, PC, PD` = chaque terme `>> 4` (8.8). Les
    /// groupes sont donnés dans l'ordre des demandes, sans regrouper deux matrices égales
    /// `[CRA][CONFIRMÉ EXP-042]` (le KO en remplit deux identiques). Plus de groupe :
    /// [`NO_GROUP`], rien n'est écrit. Les groupes non redemandés gardent leur contenu.
    pub fn add_group(&mut self, m: [i32; 4]) -> usize {
        if self.groups >= GROUPS {
            return NO_GROUP;
        }
        let g = self.groups;
        for (k, v) in m.iter().enumerate() {
            self.entries[4 * g + k][3] = (v >> 4) as u16;
        }
        self.groups += 1;
        g
    }

    /// Colle la cellule `cell` en `(x, y)` en OBJ tournés « double taille » du groupe `group`,
    /// placés par la matrice directe `m` (`CellToOams`, `0x0209E56C`, dessin de `HudDrawAnims`)
    /// `[CRA][code lu, CONFIRMÉ EXP-042]`. Pour chaque OBJ de la cellule, en fx32 :
    /// 1. `p` = sa place dans la cellule (un OBJ déjà double taille avance d'une demi-taille) ;
    /// 2. `p' = M · p`, avec `+0x1000` avant le `>> 12` (c'est ce qu'écrit le code) ;
    /// 3. son centre tourne avec lui : `+ M · (w/2, h/2) − (w/2, h/2)`, et la double taille
    ///    recule encore de `(w/2, h/2)` ;
    /// 4. `+ (x, y)`, puis au pixel le plus proche (`+0x800 >> 12`), x sur 9 bits, y sur 8.
    ///
    /// Rend les cases écrites (pour retoucher leurs tuiles, comme le KO).
    pub fn draw_cell_matrix(
        &mut self,
        cell: &Cell,
        x: i32,
        y: i32,
        m: [i32; 4],
        group: usize,
    ) -> std::ops::Range<usize> {
        self.cell_to_oams(cell, x, y, m, group, true)
    }

    /// Comme [`Oam::draw_cell_matrix`], sans double taille (le dernier argument de `CellToOams`
    /// nul, celui des objets sprites, `SpriteObjCellToOam`) : chaque OBJ garde sa taille, son
    /// coin est son centre tourné moins une demi-taille `[CRA][code lu ; CONFIRMÉ EXP-068]`
    /// (la pulsation de la validation, à l'écran-titre).
    pub fn draw_cell_matrix_normal_size(
        &mut self,
        cell: &Cell,
        x: i32,
        y: i32,
        m: [i32; 4],
        group: usize,
    ) -> std::ops::Range<usize> {
        self.cell_to_oams(cell, x, y, m, group, false)
    }

    /// `CellToOams` avec une matrice : en double taille ou non.
    fn cell_to_oams(
        &mut self,
        cell: &Cell,
        x: i32,
        y: i32,
        m: [i32; 4],
        group: usize,
        double: bool,
    ) -> std::ops::Range<usize> {
        let first = self.next;
        // La double taille recule le coin d'une demi-taille de plus.
        let back = i32::from(double);
        let mul = |a: i32, b: i32| i64::from(a) * i64::from(b);
        for obj in &cell.objs {
            if self.next >= self.end {
                break;
            }
            let (w, h) = obj.size().unwrap_or((8, 8));
            let (hw, hh) = ((w / 2) as i32, (h / 2) as i32);
            let (mut px, mut py) = (obj.x() << 12, obj.y() << 12);
            if obj.attributes[0] & 0x300 == 0x300 {
                px += hw << 12;
                py += hh << 12;
            }
            let rx = ((mul(m[0], px) + mul(m[2], py) + 0x1000) >> 12) as i32;
            let ry = ((mul(m[3], py) + mul(m[1], px) + 0x1000) >> 12) as i32;
            let cx = rx + m[0] * hw - (hw << 12) + m[2] * hh - back * (hw << 12) + (x << 12);
            let cy = ry + m[1] * hw - (hh << 12) + m[3] * hh - back * (hh << 12) + (y << 12);
            // Attribut 0 : forme, couleurs, mode gardés ; tourné double taille ; y. Attribut 1 :
            // taille gardée ; groupe (bits 9 à 13, où étaient les miroirs) ; x.
            let [a0, a1, a2] = obj.attributes;
            let mode = if double { 0x0300 } else { 0x0100 };
            let a0 = (a0 & 0xFC00) | mode | (((cy + 0x800) >> 12) as u16 & 0xFF);
            let group_bits = ((group as u16) & 0x1F) << 9;
            let a1 = (a1 & 0xC000) | group_bits | (((cx + 0x800) >> 12) as u16 & 0x1FF);
            self.entries[self.next][..3].copy_from_slice(&[a0, a1, a2]);
            self.next += 1;
        }
        first..self.next
    }

    /// La prochaine case libre de la part ouverte.
    pub fn next_free(&self) -> usize {
        self.next
    }

    /// Cache les cases de la part qui n'ont pas servi (attribut 0 seulement).
    pub fn finish(&mut self) {
        for entry in &mut self.entries[self.next..self.end] {
            entry[0] = HIDDEN;
        }
        self.next = self.end;
    }

    /// Colle la cellule `cell` avec son origine au pixel `(x, y)` (`DrawCell`, `0x020391D8`) :
    /// chaque OBJ garde ses attributs du NCER (forme, taille, tuile, priorité, palette) ; seule
    /// sa place change, `(x + obj.x, y + obj.y)`, coupée à 9 bits (x) et 8 bits (y)
    /// `[CRA][CONFIRMÉ relevé]` (OAM des 15 relevés). Une case de plus par OBJ, tant qu'il en
    /// reste.
    pub fn draw_cell(&mut self, cell: &Cell, x: i32, y: i32) {
        for obj in &cell.objs {
            self.push(obj.attributes, x + obj.x(), y + obj.y(), false);
        }
    }

    /// Colle la cellule `cell` en `(x, y)` **en tête** de la part `first..end` déjà remplie,
    /// comme si elle avait été collée la première : les OBJ de la part reculent d'autant (les
    /// derniers, cachés, tombent) ; les groupes affines (4ᵉ mot) restent en place. Ses tuiles
    /// décalées de `tile_offset`, sa palette `palette` (l'icône « Touch to Start!! » des démos
    /// du Garage, collée avant le reste par son propre dessin).
    pub fn prepend_cell(
        &mut self,
        (first, end): (usize, usize),
        cell: &Cell,
        (x, y): (i32, i32),
        tile_offset: u16,
        palette: u16,
    ) {
        let mut head = Oam::default();
        head.begin(0, 128);
        head.draw_cell(cell, x, y);
        let n = head.next.min(end - first);
        for k in (first + n..end).rev() {
            let [a, b, c, _] = self.entries[k - n];
            self.entries[k][..3].copy_from_slice(&[a, b, c]);
        }
        for (k, entry) in head.entries[..n].iter().enumerate() {
            let tile = ((entry[2] & 0x3FF) + tile_offset) & 0x3FF;
            self.entries[first + k][..3].copy_from_slice(&[
                entry[0],
                entry[1],
                (entry[2] & 0x0C00) | tile | (palette << 12),
            ]);
        }
    }

    /// Comme [`Oam::prepend_cell`], pour tout ce que colle `draw` (sans groupe affine) : rangé
    /// en tête de la part `first .. end`, les cases déjà là reculées d'autant (les dernières
    /// tombent).
    pub fn prepend_with(&mut self, (first, end): (usize, usize), draw: impl FnOnce(&mut Oam)) {
        let mut head = Oam::default();
        head.begin(0, 128);
        draw(&mut head);
        let n = head.next.min(end - first);
        for k in (first + n..end).rev() {
            let [a, b, c, _] = self.entries[k - n];
            self.entries[k][..3].copy_from_slice(&[a, b, c]);
        }
        for (k, entry) in head.entries[..n].iter().enumerate() {
            self.entries[first + k][..3].copy_from_slice(&entry[..3]);
        }
    }

    /// Comme [`Oam::draw_cell`], en OBJ tourné « double taille » avec le groupe affine 0
    /// (`HudDrawAnims`, `0x021003F0`) : la zone de dessin est deux fois plus grande, centrée
    /// sur la même place, donc son coin recule d'une demi-taille `[CRA][CONFIRMÉ relevé]`.
    pub fn draw_cell_affine(&mut self, cell: &Cell, x: i32, y: i32) {
        for obj in &cell.objs {
            let (w, h) = obj.size().unwrap_or((8, 8));
            let (w, h) = (w as i32, h as i32);
            self.push(
                obj.attributes,
                x + obj.x() - w / 2,
                y + obj.y() - h / 2,
                true,
            );
        }
    }

    /// Comme [`Oam::draw_cell`], agrandie de `scale` (fx32, 1,0 = `0x1000`) autour de l'origine
    /// de la cellule, en OBJ tourné **sans** double taille avec le groupe affine 0 (dont les
    /// paramètres sont à écrire à part : `PA` = `PD` = `FX_Inv(scale) >> 4`) : le centre de
    /// chaque OBJ s'éloigne de l'origine de `scale` fois son écart, arrondi au plus proche
    /// (`(écart × scale + 0x800) >> 12`) `[CRA][CONFIRMÉ EXP-041, relevé 8]` (mention
    /// « PERFECT » du panneau des résultats). À 1,0 tout juste, le jeu pose des OBJ ordinaires.
    pub fn draw_cell_scaled(&mut self, cell: &Cell, x: i32, y: i32, scale: i32) {
        if scale == 0x1000 {
            self.draw_cell(cell, x, y);
            return;
        }
        for obj in &cell.objs {
            let (w, h) = obj.size().unwrap_or((8, 8));
            let (w, h) = (w as i32, h as i32);
            let far = |offset: i32| (offset * scale + 0x800) >> 12;
            let cx = x + far(obj.x() + w / 2) - w / 2;
            let cy = y + far(obj.y() + h / 2) - h / 2;
            self.push_with(obj.attributes, cx, cy, 0x0100);
        }
    }

    /// Une case aux trois attributs déjà calculés (`attributes[3]`, l'attribut affine, n'est
    /// pas touché), tant qu'il en reste dans la part ouverte.
    pub fn push_raw(&mut self, attributes: [u16; 4]) {
        if self.next < self.end {
            self.entries[self.next][..3].copy_from_slice(&attributes[..3]);
            self.next += 1;
        }
    }

    fn push(&mut self, attributes: [u16; 3], x: i32, y: i32, affine: bool) {
        // Bits 8 et 9 de l'attribut 0 : tourné, double taille.
        self.push_with(attributes, x, y, if affine { 0x0300 } else { 0 });
    }

    /// Une case, les bits `rotation` (0, `0x0100` tourné, `0x0300` tourné double taille) mis
    /// dans l'attribut 0 ; tourné, avec le groupe affine 0 (bits 9 à 13 de l'attribut 1).
    fn push_with(&mut self, attributes: [u16; 3], x: i32, y: i32, rotation: u16) {
        if self.next >= self.end {
            return;
        }
        let [a0, a1, a2] = attributes;
        let mut a0 = (a0 & 0xFF00) | (y as u16 & 0xFF);
        let mut a1 = (a1 & 0xFE00) | (x as u16 & 0x1FF);
        if rotation != 0 {
            a0 |= rotation;
            a1 &= !0x3E00;
        }
        let entry = &mut self.entries[self.next];
        entry[0] = a0;
        entry[1] = a1;
        entry[2] = a2;
        self.next += 1;
    }

    /// Les 1 024 octets de l'OAM, tels que la console les range (petit-boutiste).
    pub fn to_bytes(&self) -> Vec<u8> {
        self.entries
            .iter()
            .flat_map(|e| e.iter().flat_map(|w| w.to_le_bytes()))
            .collect()
    }
}

/// Ce que l'étiquette d'un Robo affiche (fiche `H + 0x3C + 0x20·i`, remplie pendant le pas,
/// `0x020E9874`–`0x020E9A24`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    /// La place de l'étiquette (`rec + 0x14`, `+ 0x16`) : voir [`label_place`].
    pub x: i32,
    pub y: i32,
    /// PV affichés (`rec + 6`) : les PV du Robo, ramenés à 0 s'ils sont négatifs.
    pub hp: i32,
    /// PV de départ (`rec + 4`).
    pub max_hp: i32,
    /// La traînée (`rec + 8`) : les dégâts du combo en cours (`combo + 0x10`,
    /// `hadron_sim::combo`).
    pub trail: i32,
    /// La marque (`rec + 0` = `combo + 0x18`) : 1 HIT, 2 DOWN, 3 REBIRTH, 4 COMBO ; 0 rien.
    pub mark: i32,
    /// Ce qui reste du seau d'usure (`rec + 0x1C`) : voir [`steadiness`].
    pub steadiness: i32,
    /// La taille du seau (`rec + 0x18` = `body + 0x184`).
    pub endurance: i32,
}

/// La place de l'étiquette d'un Robo dont la copie de dessin est à `feet` (`S + 0x88`, ses
/// pieds) `[CRA][CONFIRMÉ EXP-040]` (10 étiquettes sur 10, `top_screen.rs`) :
/// 1. le point projeté par la caméra `camera` (œil `eye`, cible `target`) et l'objectif
///    `projection` : les matrices globales du jeu (`0x020DE2A8`, `0x020DE264`), celles qui
///    dessinent la 3D affichée avec ce HUD (dans notre découpage : la caméra du même pas) ;
/// 2. hors de l'écran et derrière l'œil (produit scalaire des directions « œil → cible » et
///    « œil → pieds » négatif) : le pixel est retourné, `(256 − x, 192 − y)` ;
/// 3. puis borné : x entre 32 et 224, y entre 32 et 160 (`0x020E9914`–`0x020E9950`).
///
/// Le cas `[[combat + 0x9420] + 0xC0] & 0x1000` (étiquettes cachées en (0, 192)) n'est pas
/// fait `[INCONNU]` : jamais vu.
pub fn label_place(
    feet: Vec3,
    camera: &[i32; 12],
    projection: &[i32; 16],
    eye: Vec3,
    target: Vec3,
) -> (i32, i32) {
    let ((mut x, mut y), inside) = world_to_screen(feet, camera, projection, Viewport::FULL);
    if !inside {
        let ahead = (target - eye).normalize();
        let toward = (feet - eye).normalize();
        if ahead.dot(toward).raw() < 0 {
            (x, y) = (256 - x, 192 - y);
        }
    }
    (x.clamp(32, 224), y.clamp(32, 160))
}

/// Ce qui reste du seau d'usure (`rec + 0x1C`) : `endurance − wear` si le seau n'est ni
/// renversé (`wear` < 0) ni plein, 0 sinon, et 0 pendant un DOWN (`S + 4` = 10 ou 11)
/// `[CRA][code lu, 0x020E9984–0x020E99E4]`.
pub fn steadiness(wear: i16, endurance: i16, down: bool) -> i32 {
    let (wear, endurance) = (i32::from(wear), i32::from(endurance));
    if down || wear < 0 || wear >= endurance {
        0
    } else {
        endurance - wear
    }
}

/// Les quatre chiffres des PV, sans zéros de tête ([`hud_digits`]).
fn hp_digits(hp: i32) -> [Option<i32>; 4] {
    hud_digits(hp.clamp(0, 9999))
}

/// Les `N` chiffres de `value`, sans zéros de tête (`None` : case vide, rien n'est collé) ;
/// « 0 » pour 0 (`HudDrawHp`, `0x020FF2A0` : diviseur de départ 10^(N − 1)) `[CRA][code lu]`.
fn hud_digits<const N: usize>(value: i32) -> [Option<i32>; N] {
    let mut divisor = 10i32.pow(N as u32 - 1);
    let (mut rest, mut started) = (value, false);
    std::array::from_fn(|k| {
        let d = rest / divisor;
        rest %= divisor;
        divisor /= 10;
        started |= d != 0 || k == N - 1;
        started.then_some(d)
    })
}

/// Les numéros de cellules de `2d_up/cell.NCER` d'une étiquette, pour P1 et pour P2
/// `[CRA][code lu, CONFIRMÉ relevé]`.
struct LabelCells {
    text: usize,
    digits: usize,
    bar: usize,
    trail: usize,
    pip: usize,
    frame: usize,
    /// Décalage vertical du texte, des pastilles et du cadre.
    d: i32,
}

const LABEL_CELLS: [LabelCells; 2] = [
    LabelCells {
        text: 21,
        digits: 22,
        bar: 32,
        trail: 5,
        pip: 63,
        frame: 61,
        d: -1,
    },
    LabelCells {
        text: 41,
        digits: 42,
        bar: 52,
        trail: 13,
        pip: 64,
        frame: 62,
        d: -2,
    },
];

/// Les cellules des marques HIT, DOWN, REBIRTH, COMBO (marque 1 à 4).
const MARK_CELLS: [usize; 4] = [0, 1, 2, 4];

/// Colle l'étiquette `label` du Robo `who` (0 : P1, 1 : P2) (`HudDrawLabels`, `0x020FFE0C`)
/// `[CRA][code lu ; texte, chiffres, barre, pastilles et cadre CONFIRMÉS relevé]`.
///
/// Origine `(sx, sy) = (x − 32, y + 8)` ; dans l'ordre :
/// 1. le texte « P1 » / « P2 » en `(sx, sy + d + 4)` ;
/// 2. les chiffres des PV en `(sx + 30 + 6k, sy + d + 4)` ;
/// 3. la marque en `(sx, sy + 12)` (jamais vue) ;
/// 4. la barre : 5 segments de 8 pixels en `(sx + 16 + 8s, sy + 8)`, un segment valant un
///    cinquième des PV de départ, un pixel un huitième de segment ; la traînée (jamais vue) est
///    collée juste avant le premier segment qui n'est pas plein, donc devant lui ;
/// 5. les pastilles de stabilité en `(sx + 25 + 11k, sy + d − 2)` : une par tiers du seau
///    qui reste, au moins une s'il en reste ;
/// 6. le cadre en `(sx, sy + d)`.
pub fn draw_label(oam: &mut Oam, cells: &CellBank, who: usize, label: &Label) {
    let c = &LABEL_CELLS[who];
    let (sx, sy) = (label.x - 32, label.y + 8);
    if !(-24..=216).contains(&sy) {
        return;
    }
    let cell = |n: usize| cells.cells.get(n);
    let mut put = |n: usize, x: i32, y: i32| {
        if let Some(cell) = cell(n) {
            oam.draw_cell(cell, x, y);
        }
    };
    put(c.text, sx, sy + c.d + 4);
    for (k, digit) in hp_digits(label.hp).into_iter().enumerate() {
        if let Some(d) = digit {
            put(c.digits + d as usize, sx + 30 + 6 * k as i32, sy + c.d + 4);
        }
    }
    if let Some(&mark) = usize::try_from(label.mark - 1)
        .ok()
        .and_then(|m| MARK_CELLS.get(m))
    {
        put(mark, sx, sy + 12);
    }

    // La barre.
    let segment = label.max_hp / 5;
    let pixel = (segment >> 3).max(1);
    let mut first_partial = true;
    for s in 0..5 {
        let x = sx + 16 + 8 * s;
        // Moins de 5 PV de départ (la mission *Perfect*) : un segment vaut 0, la barre est pleine
        // tant qu'il reste un PV `[CRA][code lu ; CONFIRMÉ EXP-074 : mis_perfect]`.
        let partial = label.hp < (s + 1) * segment.max(1) && (segment != 0 || label.hp == 0);
        if !partial {
            put(c.bar + 8, x, sy + 8);
            continue;
        }
        if !first_partial {
            put(c.bar, x, sy + 8);
            continue;
        }
        first_partial = false;
        // Jusqu'à 8, la cellule pleine, quand les PV de départ ne font pas un compte rond (les
        // handicaps) `[CRA][code lu]`.
        let filled = ((label.hp - s * segment) / pixel).max(0);
        // La traînée, devant ce segment : les dégâts récents, au plus ce qui manque.
        let trail = label.trail.min(label.max_hp - label.hp);
        let mut k = 0;
        while k < 5 && k * segment < trail {
            let j = if trail >= (k + 1) * segment {
                7
            } else {
                // 8 et plus : la cellule d'avant la dernière, pas la dernière `[CRA][code lu]`.
                match (trail - k * segment) / pixel {
                    j @ 0..8 => j,
                    _ => 6,
                }
            };
            put(c.trail + j as usize, x + filled + 8 * k, sy + 8);
            k += 1;
        }
        put(c.bar + filled as usize, x, sy + 8);
    }

    // Les pastilles.
    let third = label.endurance / 3;
    let mut pips = if third > 0 {
        label.steadiness / third
    } else {
        0
    };
    if label.steadiness != 0 {
        pips = pips.max(1);
    }
    for k in 0..pips {
        put(c.pip, sx + 25 + 11 * k, sy + c.d - 2);
    }
    put(c.frame, sx, sy + c.d);
}

/// L'horloge de « START Back » (séquence 7 `START_RETURN` de `2d_up/cell.NANR` : cellule 90
/// pendant 40 images, cellule 91, vide, pendant 40), qui avance de 2 images par tour
/// `[CRA][code lu ; période CONFIRMÉE relevé]`. Son départ exact n'est pas connu au tour près
/// `[INCONNU]` : ici, le chargement de la scène.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Blink {
    /// Images écoulées depuis le départ.
    pub frames: u32,
}

impl Blink {
    /// La cellule à coller ce tour (90 : allumé ; 91 : éteint).
    pub fn cell(self) -> usize {
        self.alternate(90, 91, 40)
    }

    /// Pour une séquence de deux cellules de `each` images chacune, en boucle : celle de ce
    /// tour.
    pub fn alternate(self, first: usize, second: usize, each: u32) -> usize {
        if self.frames % (2 * each) < each {
            first
        } else {
            second
        }
    }

    /// Un tour de plus.
    pub fn tick(&mut self) {
        self.frames = self.frames.wrapping_add(2);
    }
}

/// La place de « START Back » : l'élément de la séquence en (96, −88), dessiné en
/// `(x + 128, y + 98)` = (224, 10) `[CRA][CONFIRMÉ relevé]`.
const START_BACK: (i32, i32) = (224, 10);

/// Le compteur des coups portés à l'adversaire, en haut à gauche (`HudDrawTimerCombo`,
/// `0x020FFA44`, appelé juste après les étiquettes) `[CRA][code lu ; CONFIRMÉ relevé
/// hud_probe]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counter {
    /// « HIT » : la somme des compteurs des boîtes reçues par l'adversaire (son `combo +
    /// 0x0C`, recopié chaque tour dans `H + 0x9C`).
    pub hits: i32,
    /// « DAMAGE » : la traînée de l'étiquette de l'adversaire (`rec + 8`).
    pub damage: i32,
    /// `H + 0x94` : la ligne « HIT » et le compteur sans combo ; le bit `0x200000` de la fiche de
    /// match, levé pour une demande de mode 2, l'entraînement du Garage (`MatchSetHitCounter`,
    /// recopié par `MatchStart`) `[CRA][code lu ; H-056 confirmée]`.
    pub training: bool,
    /// `H + 0x98` : un combo d'au moins 3 coups a été vu (`combo + 0x08` ≠ 0, `0x020E5A68`) ;
    /// retombe quand la traînée s'efface.
    pub latched: bool,
    /// De combien il descend (0 : le jeu) : au large, la plaque de la survie prend son coin.
    pub drop: i32,
}

/// Les places du compteur pour la langue 1 (la seule : `0x02040340`), tables `0x02109AD0` et
/// `0x02109B68` de l'overlay 2 : textes en x = 8, chiffres à partir de x = 31 + 6.
const COUNTER_X: i32 = 8;
const COUNTER_DIGITS_X: i32 = 31;

/// Colle le compteur : rien si la traînée de l'adversaire est nulle ; sinon, si l'entraînement
/// ou un combo le permet : « HIT » (cellule 65) en (8, 8) et ses chiffres **calés à gauche**
/// (le k-ième chiffre écrit en x = 31 + 6(k + 1)), puis, si un combo a été vu ou à
/// l'entraînement, « DAMAGE » (66) en (8, 20) et ses chiffres dans **quatre cases fixes**
/// (calés à droite) ; chiffres bleus (42 + c), sans zéros de tête.
fn draw_counter(oam: &mut Oam, cells: &CellBank, counter: &Counter) {
    if counter.damage == 0 || !(counter.training || counter.latched) {
        return;
    }
    let mut put = |n: usize, x: i32, y: i32| {
        if let Some(cell) = cells.cells.get(n) {
            oam.draw_cell(cell, x, y + counter.drop);
        }
    };
    if counter.training {
        put(65, COUNTER_X, 8);
        let written = hp_digits(counter.hits).into_iter().flatten();
        for (k, d) in written.enumerate() {
            put(42 + d as usize, COUNTER_DIGITS_X + 6 * (k as i32 + 1), 8);
        }
    }
    put(66, COUNTER_X, 20);
    for (k, d) in hp_digits(counter.damage).into_iter().enumerate() {
        if let Some(d) = d {
            put(42 + d as usize, COUNTER_DIGITS_X + 6 * (k as i32 + 1), 20);
        }
    }
}

/// Le y des chiffres de la pendule : 2, ou 18 dans les modes de jeu 0 et 12 à 15
/// (`HudDrawTimerCombo`) `[CRA][code lu]`.
pub fn clock_y(mode: i32) -> i32 {
    if matches!(mode, 0 | 12..=15) { 18 } else { 2 }
}

/// Colle la pendule `clock` (en tours) : `(clock + 29) / 30` secondes, trois chiffres sans
/// zéros de tête, cellules 67 + c en (202 + 16k, `y`) ; rien si elle est négative
/// (`HudDrawTimerCombo`, `0x020FFA44`) `[CRA][code lu ; CONFIRMÉ EXP-068]`.
pub fn draw_clock(oam: &mut Oam, cells: &CellBank, clock: i32, y: i32) {
    if clock < 0 {
        return;
    }
    for (k, d) in hud_digits::<3>((clock + 29) / 30).into_iter().enumerate() {
        if let Some(cell) = d.and_then(|d| cells.cells.get(67 + d as usize)) {
            oam.draw_cell(cell, 202 + 16 * k as i32, y);
        }
    }
}

/// Ce que le HUD du haut montre pendant un tour.
#[derive(Clone, Copy, Debug, Default)]
pub struct TopHud<'a> {
    /// « START Back » (partie d'entraînement, mode 2) ; `None` : pas affiché.
    pub start_back: Option<Blink>,
    /// Les grands textes animés (READY, le compte, LAUNCH!, KO) et les cellules du KO.
    pub banners: Option<(&'a Banners, &'a CellBank)>,
    /// L'étiquette de P1 puis celle de P2 (`None` : pas de Robo).
    pub labels: [Option<Label>; 2],
    pub counter: Counter,
    /// La pendule des combats chronométrés (`Hud + 0x84` = 1) : la pendule du jeu (`Hud +
    /// 0x7C`, en tours) et le y de ses chiffres ; `None` : pas affichée.
    pub clock: Option<(i32, i32)>,
    /// « YOU> » à ce pixel ([`you_place`]) ; `None` : éteint.
    pub you: Option<(i32, i32)>,
    /// Le menu de pause (EXP-064) : ses cellules (`cell2`), celles à coller `(n°, x, y)`, et le
    /// décalage de leurs tuiles.
    pub pause: Option<PauseCells<'a>>,
}

/// Les cellules du menu de pause d'un tour : leur banque (`cell2`), celles à coller
/// `(n°, x, y)`, le décalage de leurs tuiles.
pub type PauseCells<'a> = (&'a CellBank, &'a [(usize, i32, i32)], u16);

/// La cellule de « YOU> » : 87 + `H + 0x90` (0 dans tous nos relevés : notre numéro de joueur
/// ; vérifié : code lu à 0x020E5CAC, `HudInit` reçoit `robo_index` du combat, le numéro du
/// joueur de cette console).
const YOU_CELL: usize = 87;

/// Le pixel de « YOU> » : le point `position` (notre Robo sur son dé) projeté par la caméra
/// `camera` et l'objectif `projection` (`WorldToScreen`, `0x020A6820`), sans bornes ni
/// retournement, et rangé sur 16 bits signés (`H + 0x8C`, `+0x8E`) `[CRA][code lu, 0x020E8B80]`.
pub fn you_place(position: Vec3, camera: &[i32; 12], projection: &[i32; 16]) -> (i32, i32) {
    let ((x, y), _) = world_to_screen(position, camera, projection, Viewport::FULL);
    (i32::from(x as i16), i32::from(y as i16))
}

/// « START Back » à ce tour de son clignotement.
pub fn draw_start_back(oam: &mut Oam, cells: &CellBank, blink: Blink) {
    if let Some(cell) = cells.cells.get(blink.cell()) {
        oam.draw_cell_affine(cell, START_BACK.0, START_BACK.1);
    }
}

/// L'OAM du haut d'un tour, dans l'ordre de `HudDraw` (`0x02100744`) :
/// 1. `HudDrawAnims` : « START Back », puis les grands textes et le KO ([`Banners::draw`]) ;
///    (dans le jeu, « START Back » est le lecteur 7, collé après les textes 1 à 6 : les deux ne
///    sont jamais affichés ensemble) ;
/// 2. `HudDrawLabels` : l'étiquette de P1, puis celle de P2 ;
/// 3. `HudDrawTimerCombo` : la pendule, le compteur des coups, puis « YOU> » (OBJ ordinaires) ;
///
/// le reste de la part caché.
pub fn top_oam(oam: &mut Oam, cells: &CellBank, hud: &TopHud) {
    oam.begin(TOP_FIRST, TOP_COUNT);
    if let Some(blink) = hud.start_back {
        draw_start_back(oam, cells, blink);
    }
    if let Some((banners, ko_cells)) = hud.banners {
        banners.draw(oam, cells, ko_cells);
    }
    for (who, label) in hud.labels.iter().enumerate() {
        if let Some(label) = label {
            draw_label(oam, cells, who, label);
        }
    }
    if let Some((clock, y)) = hud.clock {
        draw_clock(oam, cells, clock, y);
    }
    draw_counter(oam, cells, &hud.counter);
    if let Some((x, y)) = hud.you
        && let Some(cell) = cells.cells.get(YOU_CELL)
    {
        oam.draw_cell(cell, x, y);
    }
    // 4. `HudPauseMenu` : les cellules du menu de pause, tuiles décalées (EXP-064).
    if let Some((bank, list, offset)) = hud.pause {
        oam.draw_shifted_cells(bank, list, offset);
    }
    oam.finish();
}

impl Oam {
    /// Colle les cellules `list` (`(n°, x, y)` de `bank`), leurs numéros de tuile décalés de
    /// `offset` (les cellules du menu de pause, dont les tuiles sont rangées plus loin).
    pub fn draw_shifted_cells(&mut self, bank: &CellBank, list: &[(usize, i32, i32)], offset: u16) {
        for &(n, x, y) in list {
            if let Some(cell) = bank.cells.get(n) {
                let first = self.next;
                self.draw_cell(cell, x, y);
                for entry in &mut self.entries[first..self.next] {
                    entry[2] = (entry[2] & !0x3FF) | (((entry[2] & 0x3FF) + offset) & 0x3FF);
                }
            }
        }
    }
}

/// Le registre `MASTER_BRIGHT` d'un écran pour la valeur `fade` du fondu du combat (16,0 =
/// blanc, −16,0 = noir) : `b = fade >> 12` ; 0 si `b` = 0, `0x4000 | b` vers le blanc,
/// `0x8000 | −b` vers le noir (`0x020EC210` → `0x0203C884` / `0x0203C7E8`, ombres des deux
/// moteurs, recopiées par `0x0206A77C`) `[CRA][code lu]`. Le blanc de la fin couvre les deux
/// écrans `[CRA][observation du développeur]`.
pub fn master_brightness(fade: i32) -> u16 {
    let b = fade >> 12;
    match b {
        0 => 0,
        b if b > 0 => 0x4000 | (b as u16 & 0x1F),
        b => 0x8000 | ((-b) as u16 & 0x1F),
    }
}

/// La part de l'OAM du bas que le HUD remplit : 63 cases à partir de la case 4
/// (`0x0209DB04(H + 0x1C, 4, 0x3F, …)`) `[CRA][code lu, CONFIRMÉ 15 relevés]`.
pub const BOTTOM_FIRST: usize = 4;
pub const BOTTOM_COUNT: usize = 63;

/// Une jauge d'arme de l'écran du bas : ce qui reste sur le total, et si c'est une recharge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gauge {
    pub total: i32,
    pub left: i32,
    /// Vrai : la jauge montre une attente (vulnérabilité du pistolet, recharge de la bombe),
    /// dessinée par la cellule 6 au lieu de la 5.
    pub waiting: bool,
}

impl Gauge {
    /// Le pistolet (objet `S + 0xD08`) : pendant sa vulnérabilité (`+0x14` ≠ 0), la durée et
    /// ce qui en reste (`+0x14 − +0x0A`) ; sinon les balles d'un tir (salves × balles par
    /// salve, tir au sol ou en l'air) moins celles tirées (`+0x18`) (`0x020E5974`)
    /// `[CRA][code lu]`.
    pub fn gun(total: i32, fired: i32, recovery: i32, timer: i32) -> Self {
        if recovery != 0 {
            Self {
                total: recovery,
                left: recovery - timer,
                waiting: true,
            }
        } else {
            Self {
                total,
                left: total - fired,
                waiting: false,
            }
        }
    }

    /// La bombe (objet `S + 0x2E2C`) : pendant sa recharge (`+0x1C` ≠ 0), la recharge et ce
    /// qui en reste (`+0x1C − u16 +0x12`) ; sinon les obus d'une salve (fiche, lancer choisi au
    /// départ du combat) moins ceux lancés (`+0x08`) `[CRA][code lu]`.
    pub fn bomb(total: i32, fired: i32, last_cooldown: i32, cooldown: i32) -> Self {
        if last_cooldown != 0 {
            Self {
                total: last_cooldown,
                left: last_cooldown - cooldown,
                waiting: true,
            }
        } else {
            Self {
                total,
                left: total - fired,
                waiting: false,
            }
        }
    }
}

/// Ce que l'écran du bas affiche à un tour (bloc `H + 0xB8..0xFC`, rempli à chaque tour par
/// `0x020E5974`) `[CRA][code lu]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lower {
    /// La vitesse affichée (`H + 0xEC`) : voir [`shown_speed`].
    pub speed: i32,
    /// La vitesse du bout de la jauge (`H + 0xE8`) : voir [`top_speed`].
    pub top_speed: i32,
    pub gun: Gauge,
    pub bomb: Gauge,
    /// Pods : maximum en vol (fiche `+0xA0`) et combien on peut encore en lancer.
    pub pods: (i32, i32),
    /// Nos PV affichés et nos PV de départ (étiquette de notre Robo) : « DANGER » s'affiche à
    /// un quart ou moins, et la secousse part quand les PV changent.
    pub hp: i32,
    pub max_hp: i32,
    /// La Fusion pure (réglages du combat et jauge).
    pub fusion: FusionLower,
}

/// Ce que l'écran du bas sait de la Fusion pure (EXP-045) : trois réglages rangés par
/// `HudInit` (`0x02101354`), tirés de la préparation du combat et jamais réécrits, puis la
/// jauge recopiée à chaque tour (`0x020E5AF8`–`0x020E5B18`) `[CRA][code lu]`.
///
/// Image : trois interrupteurs posés une fois pour toutes au début du combat (« montrer la
/// jauge », « la jauge est vivante », « afficher l'invitation à toucher »), et un niveau
/// d'eau qui change à chaque tour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FusionLower {
    /// `H + 0xA8` : la jauge est montrée (0 au garage et au vrai combat de `stage001`).
    pub shown: bool,
    /// `H + 0xB0` : la jauge vivante (cellules 22 à 34 ; à jauge pleine, la pointe et la
    /// pulsation) ; sinon sa forme éteinte (cellules 35 à 47).
    pub active: bool,
    /// `H + 0xB4` : « Tap for Soulboost » à jauge pleine (si la jauge est vivante).
    pub tap: bool,
    /// `H + 0xF4` : la jauge (`G + 0x0C`).
    pub gauge: i32,
    /// `H + 0xF0` : son maximum (`G + 0x14`, 450).
    pub max: i32,
    /// `H + 0xAC` : la fusion en cours (`G + 0x08` = 3).
    pub boosted: bool,
}

impl FusionLower {
    /// La jauge est pleine : `H + 0xF4` = `H + 0xF0` (égalité stricte, `0x020FF790`).
    pub fn full(&self) -> bool {
        self.gauge == self.max
    }

    /// Le taux de remplissage en 8.8 (256 = pleine), comme `0x020FF844`–`0x020FF874` :
    /// `q = FX_Div(256,0 ; max)`, puis `(jauge × q + 0x800) >> 12` sur 64 bits
    /// `[CRA][code lu]`.
    ///
    /// Image : on calcule d'abord « combien vaut une unité de jauge » (q), puis on le
    /// multiplie par la jauge ; l'arrondi du jeu (`FX_Div`, puis + 0,5) est gardé tel quel.
    pub fn rate(&self) -> i32 {
        let q = Fx32::from_raw(0x10_0000).div(Fx32::from_raw(self.max.wrapping_shl(12)));
        ((i64::from(self.gauge) * i64::from(q.raw()) + 0x800) >> 12) as i32
    }
}

/// Les cellules des 10 segments d'une jauge (`0x02032540`), de base `base` et au taux `rate`
/// (8.8) : `p = 100 × taux / 256` (division vers zéro), puis les `p / 10` premiers segments
/// pleins (`base + 10`), le suivant à `base + p % 10`, les autres vides (`base`) ; tous pleins
/// à 256 ou plus, tous vides à 0 ou moins `[CRA][code lu]`.
///
/// Image : une règle de 10 cases ; chaque case a 11 dessins, du vide (0) au plein (10) : on
/// remplit les cases entières, puis la case entamée reçoit le dessin de son reste.
pub fn gauge_segments(base: usize, rate: i32) -> [usize; 10] {
    if rate >= 0x100 {
        return [base + 10; 10];
    }
    if rate <= 0 {
        return [base; 10];
    }
    let percent = 100 * rate / 256;
    let (whole, part) = ((percent / 10) as usize, (percent % 10) as usize);
    std::array::from_fn(|i| match i.cmp(&whole) {
        std::cmp::Ordering::Less => base + 10,
        std::cmp::Ordering::Equal => base + part,
        std::cmp::Ordering::Greater => base,
    })
}

/// La pulsation des palettes à jauge pleine (`HudPalettePulse`, `0x020FF1B4`) : un compteur
/// (`H + 0x320`, 0 au départ) `[CRA][code lu ; CONFIRMÉ EXP-045 relevé 2]`.
///
/// Image : une lampe qui s'allume et s'éteint doucement : le compteur va de −30 à 30 par pas
/// de 2, et la lampe brille de |compteur|.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pulse {
    pub counter: i32,
}

/// Les deux couleurs qui pulsent : la couleur 15 des palettes de sprites 4 et 5 du bas (copies
/// de 4 couleurs, 12 à 15, en `0x98` et `0xB8` des palettes des sprites ; les couleurs 12 à 14
/// copiées sont celles de la palette, inchangées) `[CRA][code lu ; CONFIRMÉ EXP-045 relevé 2]`.
pub const PULSE_COLORS: [usize; 2] = [4 * 16 + 15, 5 * 16 + 15];

impl Pulse {
    /// Un dessin. `full` : jauge pleine (le compteur avance de 2, et repart à −30 après 31) ;
    /// sinon il revient à 0 s'il ne l'était pas. Rend la couleur à copier dans
    /// [`PULSE_COLORS`], ou `None` quand rien n'est copié (jauge pas pleine, compteur déjà
    /// à 0).
    pub fn step(&mut self, full: bool) -> Option<u16> {
        if full {
            self.counter += 2;
            if self.counter > 31 {
                self.counter = -30;
            }
        } else if self.counter != 0 {
            self.counter = 0;
        } else {
            return None;
        }
        Some(fade_from_black(0x7FFF, self.counter.abs()))
    }
}

/// Une couleur assombrie au niveau `level` (0 noir … 31), le mode 0 de `0x0203A764` : chaque
/// canal `c` (5 bits) devient `((8c + 16) × level) >> 8` `[CRA][code lu ; CONFIRMÉ EXP-045]`
/// (le blanc donne le gris `level`).
pub fn fade_from_black(color: u16, level: i32) -> u16 {
    let level = level.clamp(0, 31) as u32;
    let channel = |shift: u32| ((((u32::from(color) >> shift) & 0x1F) * 8 + 16) * level) >> 8;
    (channel(0) | channel(5) << 5 | channel(10) << 10) as u16
}

/// `PaletteBlend` (`0x0203A764`) : la couleur à la force `strength` (31 : presque intacte,
/// 0 : teinte pleine) du mélange `mode` : 0 vers le noir, 1 vers le blanc, 2 vers le sépia,
/// 3 vers le gris, 4 vers le négatif `[CRA][code lu ; EXP-073]`.
///
/// Image : un curseur entre la photo d'origine et la même photo passée dans un filtre.
pub fn palette_blend(color: u16, strength: i32, mode: u8) -> u16 {
    let n = strength.clamp(0, 31);
    // Les trois canaux (rouge, vert, bleu), 5 bits chacun.
    let rgb = |c: u16| [0, 5, 10].map(|s| i32::from(c >> s) & 0x1F);
    let pack = |v: [i32; 3]| (v[0] | v[1] << 5 | v[2] << 10) as u16;
    let [r, g, b] = rgb(color);
    // La luminance (`ColorToGray555`) : chaque canal ramené à 0..1 en 20.12 (divisé par 31),
    // pesé 0,299 / 0,587 / 0,114, chaque produit arrondi au plus près.
    let weigh = |c: i32, k: i32| ((c << 12) / 31 * k + 0x800) >> 12;
    let luma = weigh(b, 0x1D3) + weigh(r, 0x4C9) + weigh(g, 0x964);
    let tinted = match mode {
        0 => return fade_from_black(color, n),
        // Vers le blanc : le noir du négatif, retourné.
        1 => return pack(rgb(color).map(|c| 31 - (((31 - c) * 8 * n) >> 8))),
        // `ColorToSepia555` : la luminance × 30, 25 et 18.
        2 => [
            luma * 0x1E / 0x1000,
            luma * 0x19 / 0x1000,
            luma * 0x12 / 0x1000,
        ],
        3 => [(luma * 31) >> 12; 3],
        // `ColorInvert555`.
        4 => [31 - r, 31 - g, 31 - b],
        // Un mode inconnu : `PaletteBlend` n'écrit rien.
        _ => return color,
    };
    // `Rgb555Lerp32` : de la teinte vers l'origine, en 32e, sur des canaux en 24.8.
    let lerp = |from: i32, to: i32| (n * (((from - to) << 8) / 32) + (to << 8)) >> 8;
    pack([lerp(r, tinted[0]), lerp(g, tinted[1]), lerp(b, tinted[2])])
}

/// `BG0CNT` du bas que `HudDrawLower` écrit **directement** (pas par les ombres) quand la jauge
/// est montrée : la silhouette `bg0_A` (carte au bloc 8), ou pendant la fusion `bg0_B` (9) à
/// la page 0 du lecteur 1 du bas et `bg0_C` (10) à sa page 1 (`AnimCellCurrentPage`,
/// `0x0209D2F4` : la page en cours d'un lecteur) ; `None` : pas d'écriture (jauge cachée)
/// `[CRA][code lu ; CONFIRMÉ EXP-045 relevé 2]`. Le jeu saute aussi l'écriture quand
/// `0x0203C6EC()` vaut 1 ou 16 (`[INCONNU]` : jamais vu en combat).
pub fn silhouette_bg0cnt(fusion: &FusionLower, clock: Blink) -> Option<u16> {
    if !fusion.shown {
        return None;
    }
    let map: u16 = match (fusion.boosted, clock.alternate(0, 1, 40)) {
        (false, _) => 8,
        (true, 0) => 9,
        (true, _) => 10,
    };
    // `(ancien & 0x43) | 0x80 | carte << 8 | 8` : priorité 0, 256 couleurs, tuiles au bloc 2.
    Some(0x80 | map << 8 | 0x08)
}

/// La vitesse affichée (`0x020E59EC`–`0x020E5A38`) : en l'air (`S + 1` = 2) ou pendant
/// l'attaque chargée (`S + 4` = 8), la longueur de l'élan (`VEC_Mag`), sinon la vitesse au
/// sol ; décalée de 6 (1,0 = 64), au plus 999 `[CRA][code lu ; CONFIRMÉ relevés]`.
pub fn shown_speed(airborne_or_charging: bool, velocity: Vec3, ground_speed: i32) -> i32 {
    let raw = if airborne_or_charging {
        velocity.length().raw()
    } else {
        ground_speed
    };
    (raw >> 6).min(999)
}

/// La vitesse du bout de la jauge, calculée au départ du combat (`0x020E5C28`–`0x020E5C60`) :
/// la poussée en l'air (`S + 0x3A10`), remplacée par la vitesse de l'airdash (`S + 0x3A24`) si
/// elle est plus grande et que le corps n'est pas de type 1, puis au moins la vitesse au sol
/// (`S + 0x39F8`) ; décalée de 6 `[CRA][code lu ; 384 relevé pour SP_07 + Standard Legs]`.
pub fn top_speed(air_push: i32, airdash_speed: i32, body_type_1: bool, ground_max: i32) -> i32 {
    let mut top = air_push;
    if top < airdash_speed && !body_type_1 {
        top = airdash_speed;
    }
    top.max(ground_max) >> 6
}

/// La borne droite de la fenêtre WIN0 de l'écran du bas : la jauge de vitesse jaune, 40 crans
/// de 6 pixels à partir de x = 14 (`0x020FF3A8`–`0x020FF3E8`) `[CRA][CONFIRMÉ 15 relevés]`.
pub fn speed_window_right(speed: i32, top_speed: i32) -> i32 {
    let notches = if top_speed > 0 {
        speed.min(top_speed) * 40 / top_speed
    } else {
        0
    };
    6 * notches + 14
}

/// La secousse de l'écran du bas (`0x020FF938`) : quand nos PV affichés changent, les quatre
/// fonds défilent cinq tours de suite selon la table `0x02109ABC`, puis reviennent à 0 ; les
/// sprites et WIN1 suivent (décalés de l'opposé) `[CRA][code lu ; jamais relevée]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shake {
    /// Les PV vus au dernier tour (`H + 0x324`, nos PV de départ au début).
    pub last_hp: i32,
    /// Le tour de secousse en cours (`H + 0x32C`), si elle court (`H + 0x328`).
    pub step: Option<usize>,
}

/// Les défilements de la secousse, tour par tour (`0x02109ABC`, lu dans l'overlay 2).
const SHAKE: [(i16, i16); 5] = [(-1, 0), (3, 2), (-2, -1), (0, 3), (1, -1)];

impl Shake {
    pub fn new(start_hp: i32) -> Self {
        Self {
            last_hp: start_hp,
            step: None,
        }
    }

    /// Un tour : le défilement des fonds du bas (x, y).
    pub fn tick(&mut self, hp: i32) -> (i16, i16) {
        if hp != self.last_hp {
            self.step = Some(0);
        }
        self.last_hp = hp;
        match self.step {
            Some(k) if k < SHAKE.len() => {
                self.step = Some(k + 1);
                SHAKE[k]
            }
            _ => {
                self.step = None;
                (0, 0)
            }
        }
    }
}

/// Les trois chiffres de la vitesse, zéros de tête compris (`0x020FF2A0`, drapeau 1).
fn speed_digits(speed: i32) -> [i32; 3] {
    let s = speed.clamp(0, 999);
    [s / 100, s / 10 % 10, s % 10]
}

/// L'OAM du bas d'un tour (`HudDrawLower`, `0x020FF364`), tout décalé de `-scroll` (la
/// secousse) `[CRA][code lu ; ordre et places CONFIRMÉS 15 relevés]` :
/// 1. la vitesse, 3 chiffres (cellules 11 à 20) en `(184 + 8k, 48)` ;
/// 2. « SPEED » (9) en (168, 30), « hm/s » (10) en (180, 64) ;
/// 3. les icônes pistolet, bombe, pod (0, 1, 2) en (4, 40), (4, 72), (4, 104) ;
/// 4. les jauges du pistolet puis de la bombe (cellule 5, ou 6 en attente) en
///    `(reste · 56 / total − 24, 52 + 32i)` : elles glissent sous leur icône ;
/// 5. les pods : un hexagone par pod en `(34 + 18k, 112)`, vert (3) s'il reste à lancer,
///    sinon éteint (4) ;
/// 6. « DANGER » (séquence 0 : cellules 7 et 8, 32 images chacune) en (96, 64) si nos PV
///    sont au quart de ceux du départ ou moins ;
/// 7. la Fusion pure, si le combat la montre (`H + 0xA8`) : voir [`fusion_cells`].
///
/// `clock` : l'horloge commune des lecteurs 0 (« DANGER ») et 1 (« Tap for Soulboost ») du
/// bas, partis ensemble. `to_start` : l'icône « Touch to Start!! » des démos (sa cellule et sa
/// place), collée avant tout le reste, sans la secousse.
pub fn bottom_oam(
    oam: &mut Oam,
    cells: &CellBank,
    lower: &Lower,
    clock: Blink,
    scroll: (i16, i16),
    to_start: Option<(&Cell, i32, i32)>,
) {
    let (ox, oy) = (-i32::from(scroll.0), -i32::from(scroll.1));
    oam.begin(BOTTOM_FIRST, BOTTOM_COUNT);
    if let Some((cell, x, y)) = to_start {
        draw_to_start(oam, cell, x, y);
    }
    let cell = |n: usize| cells.cells.get(n);
    let mut put = |n: usize, x: i32, y: i32| {
        if let Some(cell) = cell(n) {
            oam.draw_cell(cell, ox + x, oy + y);
        }
    };
    // Les chiffres de la vitesse reçoivent le décalage **deux fois** : leur place de départ
    // (184, 48) le reçoit déjà (`0x020FF430`), puis chaque chiffre encore au collage
    // (`0x020FF484`–`0x020FF488`). Pendant la secousse, ils bougent donc deux fois plus que le
    // reste `[CRA][code lu ; CONFIRMÉ EXP-043]`.
    for (k, d) in speed_digits(lower.speed).into_iter().enumerate() {
        put(11 + d as usize, 184 + ox + 8 * k as i32, 48 + oy);
    }
    put(9, 168, 30);
    put(10, 180, 64);
    for (i, icon) in [0, 1, 2].into_iter().enumerate() {
        put(icon, 4, 40 + 32 * i as i32);
    }
    for (i, gauge) in [lower.gun, lower.bomb].into_iter().enumerate() {
        let x = if gauge.total != 0 {
            gauge.left * 56 / gauge.total - 24
        } else {
            -24
        };
        put(if gauge.waiting { 6 } else { 5 }, x, 52 + 32 * i as i32);
    }
    let (max, left) = lower.pods;
    for k in 0..max {
        put(if k < left { 3 } else { 4 }, 34 + 18 * k, 112);
    }
    if lower.hp <= lower.max_hp >> 2 {
        put(clock.alternate(7, 8, 32), 96, 64);
    }
    for (n, x, y) in fusion_cells(&lower.fusion, clock) {
        put(n, x, y);
    }
    oam.finish();
}

/// Colle la cellule de l'icône « Touch to Start!! » (`SpriteObjCellToOam`) : ses tuiles
/// décalées de la place de ses caractères (`0x4000`, par blocs de 128 octets) et sa palette
/// (11, `CellSetObjPalette`) `[CRA][code lu]`.
fn draw_to_start(oam: &mut Oam, cell: &Cell, x: i32, y: i32) {
    const TILE_OFFSET: u16 = (hadron_assets::TO_START_TILES_AT / 128) as u16;
    let first = oam.next;
    oam.draw_cell(cell, x, y);
    for entry in &mut oam.entries[first..oam.next] {
        let tile = ((entry[2] & 0x3FF) + TILE_OFFSET) & 0x3FF;
        entry[2] = (entry[2] & 0x0C00) | tile | ((hadron_assets::TO_START_PALETTE as u16) << 12);
    }
}

/// Les cellules de la Fusion pure, dans l'ordre de `HudDrawLower` (`0x020FF770`–`0x020FF8BC`),
/// en (x, y) avant le décalage de la secousse `[CRA][code lu ; CONFIRMÉ EXP-045]` :
/// 1. jauge vivante et pleine : « Tap for Soulboost » (si `tap`), la cellule en cours du
///    lecteur 1 du bas (séquence 1 : cellules 21 puis 48, 40 images chacune) en (0, 160) ;
///    puis la pointe (cellule 23) en (0, 0) ;
/// 2. la jauge (`DrawGauge`, `0x020390F8`), dès qu'elle est montrée, 12 cellules : la pointe
///    en (0, 0) à taux plein seulement, le cadre en (0, 0), puis les 10 segments
///    ([`gauge_segments`]) en (72 + 16i, 0). Vivante : pointe 23, cadre 22, segments à partir
///    de 24 ; éteinte : 36, 35, à partir de 37.
///
/// À jauge vivante et pleine, la pointe est donc collée deux fois.
pub fn fusion_cells(fusion: &FusionLower, clock: Blink) -> Vec<(usize, i32, i32)> {
    let mut out = Vec::new();
    if !fusion.shown {
        return out;
    }
    if fusion.active && fusion.full() {
        if fusion.tap {
            out.push((clock.alternate(21, 48, 40), 0, 160));
        }
        out.push((23, 0, 0));
    }
    let (tip, frame, base) = if fusion.active {
        (23, 22, 24)
    } else {
        (36, 35, 37)
    };
    let rate = fusion.rate();
    if rate == 0x100 {
        out.push((tip, 0, 0));
    }
    out.push((frame, 0, 0));
    for (i, n) in gauge_segments(base, rate).into_iter().enumerate() {
        out.push((n, 72 + 16 * i as i32, 0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les cinq mélanges de `PaletteBlend` à teinte pleine (force 0), puis le sépia à mi-course.
    #[test]
    fn palette_blend_tints() {
        let white = 0x7FFF;
        assert_eq!(palette_blend(white, 0, 0), 0, "le noir");
        assert_eq!(palette_blend(0, 0, 1), white, "le blanc");
        let sepia = 30 | 25 << 5 | 18 << 10;
        assert_eq!(palette_blend(white, 0, 2), sepia, "le sépia du blanc");
        // Le rouge pur pèse 0,299 : le gris 9.
        assert_eq!(palette_blend(0x001F, 0, 3), 9 | 9 << 5 | 9 << 10, "le gris");
        assert_eq!(palette_blend(0x03E0, 0, 4), 0x7C1F, "le négatif du vert");
        // À mi-course, chaque canal a fait la moitié du chemin (en 32e, arrondi vers le bas).
        assert_eq!(palette_blend(white, 16, 2), 30 | 28 << 5 | 24 << 10);
        // À la force 31, le mélange n'est pas tout à fait l'identité (31 / 32 du chemin).
        assert_eq!(palette_blend(white, 31, 2), 30 | 30 << 5 | 30 << 10);
    }

    #[test]
    fn hp_digits_drop_leading_zeros() {
        assert_eq!(hp_digits(1000), [Some(1), Some(0), Some(0), Some(0)]);
        assert_eq!(hp_digits(834), [None, Some(8), Some(3), Some(4)]);
        assert_eq!(hp_digits(0), [None, None, None, Some(0)]);
        assert_eq!(hp_digits(-5), [None, None, None, Some(0)]);
    }

    #[test]
    fn steadiness_follows_the_wear_bucket() {
        assert_eq!(steadiness(0, 1000, false), 1000);
        assert_eq!(steadiness(400, 1000, false), 600);
        assert_eq!(steadiness(1000, 1000, false), 0);
        assert_eq!(steadiness(-1, 1000, false), 0);
        assert_eq!(steadiness(0, 1000, true), 0);
    }

    /// Couples (vitesse, borne droite de WIN0) relevés (hud.md), jauge au bout à 384.
    #[test]
    fn speed_window_follows_the_speed() {
        for (speed, right) in [
            (0, 14),
            (68, 56),
            (115, 80),
            (131, 92),
            (383, 248),
            (384, 254),
        ] {
            assert_eq!(speed_window_right(speed, 384), right, "vitesse {speed}");
        }
    }

    #[test]
    fn brightness_goes_up_to_white_and_down_to_black() {
        assert_eq!(master_brightness(0), 0);
        assert_eq!(master_brightness(0x0FFF), 0);
        assert_eq!(master_brightness(8 << 12), 0x4008);
        assert_eq!(master_brightness(16 << 12), 0x4010);
        assert_eq!(master_brightness(-(16 << 12)), 0x8010);
    }

    #[test]
    fn shake_runs_five_turns_when_hp_change() {
        let mut shake = Shake::new(1000);
        assert_eq!(shake.tick(1000), (0, 0));
        let seen: Vec<_> = (0..6).map(|_| shake.tick(980)).collect();
        assert_eq!(seen, [(-1, 0), (3, 2), (-2, -1), (0, 3), (1, -1), (0, 0)]);
    }

    /// Jauge de 450 : pleine = taux 256 ; 150 → 85 → 33 % → 3 segments pleins, le 4ᵉ au
    /// dessin 3.
    #[test]
    fn fusion_gauge_fills_ten_segments() {
        let at = |gauge| FusionLower {
            gauge,
            max: 450,
            ..FusionLower::default()
        };
        assert_eq!(at(450).rate(), 256);
        assert_eq!(at(150).rate(), 85);
        assert_eq!(at(0).rate(), 0);
        assert_eq!(
            gauge_segments(24, 85),
            [34, 34, 34, 27, 24, 24, 24, 24, 24, 24]
        );
        assert_eq!(gauge_segments(24, 256), [34; 10]);
        assert_eq!(gauge_segments(37, 0), [37; 10]);
    }

    /// Les couleurs relevées (EXP-045, relevé 2) : 0, 2, …, 30, puis −30 (même gris), −28…
    #[test]
    fn pulse_goes_up_and_down_in_grey() {
        let mut pulse = Pulse::default();
        assert_eq!(pulse.step(false), None);
        assert_eq!(pulse.step(true), Some(0x0842));
        for _ in 0..14 {
            pulse.step(true);
        }
        assert_eq!(pulse.counter, 30);
        assert_eq!(fade_from_black(0x7FFF, 30), 0x7BDE);
        assert_eq!(pulse.step(true), Some(0x7BDE));
        assert_eq!(pulse.counter, -30);
        assert_eq!(pulse.step(true), Some(0x739C));
        assert_eq!(pulse.step(false), Some(0x0000));
        assert_eq!(pulse.step(false), None);
    }

    #[test]
    fn silhouette_switches_maps_during_the_fusion() {
        let mut fusion = FusionLower::default();
        assert_eq!(silhouette_bg0cnt(&fusion, Blink::default()), None);
        fusion.shown = true;
        assert_eq!(silhouette_bg0cnt(&fusion, Blink::default()), Some(0x0888));
        fusion.boosted = true;
        assert_eq!(
            silhouette_bg0cnt(&fusion, Blink { frames: 0 }),
            Some(0x0988)
        );
        assert_eq!(
            silhouette_bg0cnt(&fusion, Blink { frames: 40 }),
            Some(0x0A88)
        );
    }

    #[test]
    fn start_back_blinks_every_forty_frames() {
        let mut blink = Blink::default();
        assert_eq!(blink.cell(), 90);
        for _ in 0..20 {
            blink.tick();
        }
        assert_eq!(blink.cell(), 91);
        for _ in 0..20 {
            blink.tick();
        }
        assert_eq!(blink.cell(), 90);
    }
}
