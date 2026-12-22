//! Le calque de texte d'un écran (EXP-067, Save, partie d2) : la pile des cases de texte, leur
//! découpage en sprites et leur OAM, comme le système de texte du jeu (`TextSlotOpenNext`,
//! `TextSlotCloseLast`, `TextClearPage`, `TextLayerBuildOam`, `NNS_G2dCharCanvasMakeCell1D`)
//! `[CRA][code lu ; CONFIRMÉ EXP-067]`.
//!
//! Image : un tableau où l'on colle des feuilles. Chaque « case » est une feuille découpée en
//! morceaux de taille permise (les sprites) ; on les empile : ouvrir une case pose une feuille
//! neuve après la dernière (dans la mémoire des sprites comme dans l'OAM), fermer retire la
//! dernière. L'étiquette de la roue, la question, la liste et les messages de la carte sont des
//! cases de ce même calque.

use crate::hud2d::{HIDDEN, Oam};
use crate::text::{Canvas, Pitch, Slate};
use hadron_formats::Font;

/// Une boîte de texte (`TextSetBox` : x, y, largeur, hauteur, en pixels).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextBox {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl TextBox {
    /// Sa taille en tuiles, arrondie au-dessus (`TextSlotOpenNext`).
    fn tiles(&self) -> (u32, u32) {
        (self.width.div_ceil(8), self.height.div_ceil(8))
    }
}

/// Le découpage d'une toile de `columns` × `rows` tuiles en sprites (`NNS_G2dCharCanvasMakeCell1D`,
/// tuiles 1D à la suite depuis `tile`, en unités de 128 octets) ; les tuiles d'un sprite à la
/// suite de celles du précédent `[CRA][CONFIRMÉ EXP-067]`. Une découpe récursive d'une zone :
/// 1. le plus grand sprite qui y tient : hauteur, la plus grande puissance de 2 (8 tuiles au
///    plus) ; largeur, la plus grande puissance de 2 d'au plus 8 tuiles et le double de la
///    hauteur ; un sprite de 2 ou 1 tuile de large n'a que 4 tuiles de haut au plus (16 × 64 et
///    8 × 64 n'existent pas) ;
/// 2. la zone pavée de ce sprite autant qu'il tient, rangée par rangée, de gauche à droite ;
/// 3. puis, de la même façon, la bande à droite du pavage (de sa hauteur), la bande en dessous
///    (de sa largeur), et le coin.
///
/// Mesurée sur Save, System, la fiche du bas et la liste de Notes, et la liste d'Items (22 × 14 :
/// le coin de 6 × 6 en 32 × 32, 16 × 32, 32 × 16, 16 × 16).
// Une rangée d'une tuile (la liste de Battle Data, 22 × 9) : des 32 × 8 `[CRA][CONFIRMÉ
// EXP-067]`. Un sprite qui commencerait au milieu d'une unité de 128 octets n'est pas permis
// (jamais vu : seul le dernier sprite d'une case peut finir sur une demi-unité).
pub fn box_slates(columns: u32, rows: u32, tile: usize) -> Vec<Slate> {
    box_slates_unit(columns, rows, tile, 128)
}

/// Comme [`box_slates`], les numéros de tuile en unités de `unit` octets (64 : le moteur A du
/// classement de l'arcade, `[CRA][CONFIRMÉ EXP-073 : OAM relevée, tuiles 0x340, 0x344, 0x346]`).
pub fn box_slates_unit(columns: u32, rows: u32, tile: usize, unit: usize) -> Vec<Slate> {
    let mut out = Vec::new();
    let mut tiles = 0;
    split(&mut out, &mut tiles, (tile, unit), (0, 0, columns, rows));
    out
}

/// Un pas de [`box_slates`] sur la zone (x, y, largeur, hauteur), en tuiles.
fn split(
    out: &mut Vec<Slate>,
    tiles: &mut u32,
    (tile, unit): (usize, usize),
    (x, y, w, h): (u32, u32, u32, u32),
) {
    if w == 0 || h == 0 {
        return;
    }
    let pow2 = |n: u32, cap: u32| 1 << n.min(cap).ilog2();
    let tall = pow2(h, 8);
    // Une rangée d'une tuile prend le 32 × 8 (forme 4:1) : le seul cas où le sprite est plus
    // de deux fois plus large que haut.
    let wide = if tall == 1 { 4 } else { 2 * tall };
    let bw = pow2(w, wide.min(8));
    let bh = if bw <= 2 { tall.min(4) } else { tall };
    let (nx, ny) = (w / bw, h / bh);
    for row in 0..ny {
        for col in 0..nx {
            assert!(
                (*tiles as usize * 32).is_multiple_of(unit),
                "sprite au milieu d'une unité de tuiles"
            );
            out.push(Slate {
                x: 8 * (x + col * bw),
                y: 8 * (y + row * bh),
                columns: bw,
                rows: bh,
                tile: tile + *tiles as usize * 32 / unit,
            });
            *tiles += bw * bh;
        }
    }
    let (pw, ph) = (nx * bw, ny * bh);
    split(out, tiles, (tile, unit), (x + pw, y, w - pw, ph));
    split(out, tiles, (tile, unit), (x, y + ph, pw, h - ph));
    split(out, tiles, (tile, unit), (x + pw, y + ph, w - pw, h - ph));
}

/// Une case ouverte : sa boîte, sa première tuile (unités de 128 octets), ses sprites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub area: TextBox,
    pub tile: usize,
    pub slates: Vec<Slate>,
}

/// Le calque de texte d'un écran.
#[derive(Clone, Debug)]
pub struct TextLayer {
    /// La première case d'OAM du calque et leur nombre (`TextSysSetOamRange`).
    pub first_oam: usize,
    pub oam_count: usize,
    /// La première tuile des cases (`+0x10B4`), et la palette de leurs sprites.
    pub first_tile: usize,
    pub palette: u16,
    /// La première tuile des icônes en ligne (`+0x14`) : 8 sous celle des cases pour les deux
    /// systèmes communs (`MessageBoxTextSysInitUpper`, `TextLowerScreenSysCreate`), ailleurs
    /// celle que l'écran donne à `TextSysCreateBitmapMode` `[CRA][code lu]`.
    pub icon_tile: usize,
    /// L'unité des numéros de tuile, en octets (128 ; 64 quand `DISPCNT` range les sprites par 64).
    pub unit: usize,
    /// La boîte courante (`TextSetBox`) et la priorité des sprites du texte écrit
    /// (`TextSetObjPriority`, `+0x2C`).
    pub area: TextBox,
    pub priority: u16,
    /// Les cases 1 à 14 (`+0x2F` en compte le nombre ouvert ; la case 0 ne sert pas).
    slots: [Option<Slot>; 15],
    count: usize,
    /// La palette et la priorité de chaque n° de case, posées quand on y écrit, gardées quand
    /// elle se rouvre (une case jamais écrite : 0 et 0) `[CRA][CONFIRMÉ EXP-067]`.
    marks: [(u16, u16); 15],
    /// Le décalage de chaque case (`TextSlotSetOffset`, `+0x30` + 4 n), remis à 0 à l'ouverture.
    offsets: [(i32, i32); 15],
    /// Les icônes en ligne posées (`TextDrawInlineIcon`) : leur coin haut gauche à l'écran, la
    /// palette et la priorité de leur case ; leurs tuiles depuis `icon_tile` (une unité
    /// de 128 octets chacune), dans l'ordre `[CRA][CONFIRMÉ EXP-067 G4 d]`.
    icons: Vec<(i32, i32, u16, u16, usize)>,
}

impl TextLayer {
    pub fn new(first_oam: usize, oam_count: usize, first_tile: usize, palette: u16) -> Self {
        Self {
            first_oam,
            oam_count,
            first_tile,
            palette,
            icon_tile: first_tile.saturating_sub(8),
            unit: 128,
            area: TextBox {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            },
            priority: 0,
            slots: Default::default(),
            count: 0,
            marks: [(0, 0); 15],
            offsets: [(0, 0); 15],
            icons: Vec::new(),
        }
    }

    /// `TextPrintf` dans la dernière case ouverte, à l'encre `ink` : les lettres peintes, les icônes
    /// en ligne posées (leur planche `art` : `hadron_assets::load_text_icons`).
    pub fn print(&mut self, vram: &mut [u8], font: &Font, art: &[u8], ink: u8, text: &str) {
        let Some(canvas) = self.current(ink) else {
            return;
        };
        let icons = canvas.print(vram, font, text, Pitch::Proportional);
        self.place_icons(vram, art, &icons);
    }

    /// Les icônes en ligne `icons` (rendues par [`crate::text::Canvas::print`] dans la dernière
    /// case ouverte) : leurs tuiles copiées depuis `art` (128 octets chacune) depuis
    /// `icon_tile`, en palette du calque + 1.
    pub fn place_icons(&mut self, vram: &mut [u8], art: &[u8], icons: &[crate::text::InlineIcon]) {
        let Some(slot) = self.slots[self.count].as_ref() else {
            return;
        };
        let (x, y) = (slot.area.x, slot.area.y);
        for icon in icons {
            let k = self.icons.len();
            let n = usize::from(icon.number);
            let at = (self.icon_tile + k) * 128;
            if let (Some(from), Some(to)) =
                (art.get(n * 128..n * 128 + 128), vram.get_mut(at..at + 128))
            {
                to.copy_from_slice(from);
            }
            self.icons.push((
                x + icon.x,
                y + icon.y,
                self.palette + 1,
                self.priority,
                self.count,
            ));
        }
    }

    /// Les icônes oubliées (`TextUpperScreenResetAll`).
    pub fn forget_icons(&mut self) {
        self.icons.clear();
    }

    /// `TextSlotSetOffset(x, y, n)` : le décalage de dessin de la case `n`.
    pub fn set_offset(&mut self, n: usize, x: i32, y: i32) {
        self.offsets[n] = (x, y);
    }

    /// Décale de `dx` pixels le dessin de la dernière case ouverte, en plus de son décalage du
    /// jeu (au large, l'étiquette de la roue recentrée : sur une copie, au dessin seulement).
    pub fn nudge_last(&mut self, dx: i32) {
        if self.count > 0 {
            self.offsets[self.count].0 += dx;
        }
    }

    /// `TextSetBox`.
    pub fn set_box(&mut self, area: TextBox) {
        self.area = area;
    }

    /// `TextSlotOpenNext` : une case de la boîte courante, ses tuiles après celles de la case
    /// d'avant (sa taille × 32 octets / 128, arrondie en dessous, + 1), sinon depuis la
    /// première ; sa toile vidée (`TextClear0209BABC`).
    pub fn open_next(&mut self, vram: &mut [u8]) {
        self.count += 1;
        let n = self.count;
        let tile = match &self.slots[n - 1] {
            Some(prev) => {
                let (c, r) = prev.area.tiles();
                prev.tile + (c * r) as usize * 32 / self.unit + 1
            }
            None => self.first_tile,
        };
        let (c, r) = self.area.tiles();
        let slot = Slot {
            area: self.area,
            tile,
            slates: box_slates_unit(c, r, tile, self.unit),
        };
        self.canvas_of(&slot, 8).clear(vram);
        self.slots[n] = Some(slot);
        self.offsets[n] = (0, 0);
    }

    /// `TextSlotCloseLast` : rend faux s'il n'y avait aucune case.
    pub fn close_last(&mut self) -> bool {
        if self.count == 0 {
            return false;
        }
        // Ses icônes en ligne partent avec elle, comme ses lettres `[CRA][CONFIRMÉ AJ5 :
        // rival_lunax_yes, la tête de mort de l'annonce revenue dans la réplique suivante]`.
        let n = self.count;
        self.icons.retain(|icon| icon.4 != n);
        self.slots[self.count] = None;
        self.count -= 1;
        true
    }

    /// `TextClearPage` : la dernière case fermée puis rouverte (vide) dans la boîte courante.
    pub fn clear_page(&mut self, vram: &mut [u8]) {
        if self.close_last() {
            self.open_next(vram);
        }
    }

    /// La toile d'une case, écrite à l'encre `ink`.
    fn canvas_of<'a>(&self, slot: &'a Slot, ink: u8) -> Canvas<'a> {
        Canvas {
            width: slot.area.width,
            height: slot.area.height,
            slates: &slot.slates,
            ink,
            unit: self.unit,
        }
    }

    /// La toile de la dernière case ouverte, s'il y en a une, pour y écrire : la case prend la
    /// palette du calque et la priorité courante.
    pub fn current(&mut self, ink: u8) -> Option<Canvas<'_>> {
        if self.count == 0 || self.slots[self.count].is_none() {
            return None;
        }
        self.marks[self.count] = (self.palette, self.priority);
        let slot = self.slots[self.count].as_ref()?;
        Some(self.canvas_of(slot, ink))
    }

    /// `TextLayerBuildOam` : les sprites des cases, dans l'ordre des cases, depuis la première
    /// case d'OAM du calque ; les cases d'OAM restantes du calque cachées (attribut 0 seul).
    pub fn build_oam(&self, oam: &mut Oam) {
        let mut k = self.first_oam;
        // Les icônes en ligne d'abord : 16 × 16 (carré, taille 1).
        // Chacune avec le décalage de sa case, comme ses lettres (une « lettre posée » du jeu).
        for (i, &(x, y, palette, priority, n)) in self.icons.iter().enumerate() {
            let (x, y) = (x + self.offsets[n].0, y + self.offsets[n].1);
            // Seules les lettres posées dans −12 < x < 256, −12 < y < 192 entrent dans l'OAM ;
            // les autres n'y prennent pas de case, la tuile garde le rang de la lettre
            // `[CRA][code lu : TextLayerBuildOam ; CONFIRMÉ M6-c0 : état 2D relevé, rival_pete_yes,
            // l'icône écartée à x = −13 pendant le glissement de la réplique]`.
            if !(-12 < x && x < 256 && -12 < y && y < 192) {
                continue;
            }
            let tile = (self.icon_tile + i) as u16;
            oam.entries[k][..3].copy_from_slice(&[
                (y as u16) & 0xFF,
                0x4000 | (x as u16 & 0x1FF),
                tile | palette << 12 | priority << 10,
            ]);
            k += 1;
        }
        for (n, slot) in self.slots.iter().enumerate() {
            let Some(slot) = slot else { continue };
            let (palette, priority) = self.marks[n];
            let (dx, dy) = self.offsets[n];
            for s in &slot.slates {
                let mut entry =
                    crate::system_scene::obj_entry(slot.area.x + dx, slot.area.y + dy, s, palette);
                entry[2] |= priority << 10;
                oam.entries[k][..3].copy_from_slice(&entry[..3]);
                k += 1;
            }
        }
        for entry in &mut oam.entries[k..self.first_oam + self.oam_count] {
            entry[0] = HIDDEN;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slate(x: u32, y: u32, columns: u32, rows: u32, tile: usize) -> Slate {
        Slate {
            x,
            y,
            columns,
            rows,
            tile,
        }
    }

    #[test]
    fn the_rule_gives_the_measured_boxes() {
        // Save : la question (216 × 48) et la liste (40 × 48), relevées dans l'OAM.
        let question = box_slates(27, 6, 0x3C1);
        let sizes: Vec<(u32, u32, u32, u32, usize)> = question
            .iter()
            .map(|s| (s.x, s.y, s.columns, s.rows, s.tile))
            .collect();
        assert_eq!(
            sizes,
            [
                (0, 0, 8, 4, 0x3C1),
                (64, 0, 8, 4, 0x3C9),
                (128, 0, 8, 4, 0x3D1),
                (192, 0, 2, 4, 0x3D9),
                (208, 0, 1, 4, 0x3DB),
                (0, 32, 4, 2, 0x3DC),
                (32, 32, 4, 2, 0x3DE),
                (64, 32, 4, 2, 0x3E0),
                (96, 32, 4, 2, 0x3E2),
                (128, 32, 4, 2, 0x3E4),
                (160, 32, 4, 2, 0x3E6),
                (192, 32, 2, 2, 0x3E8),
                (208, 32, 1, 2, 0x3E9),
            ]
        );
        assert_eq!(
            box_slates(5, 6, 0x3EA),
            [
                slate(0, 0, 4, 4, 0x3EA),
                slate(32, 0, 1, 4, 0x3EE),
                slate(0, 32, 4, 2, 0x3EF),
                slate(32, 32, 1, 2, 0x3F1),
            ]
        );
        // System : l'aide (0xD8 × 0x20) et une étiquette (0x50 × 0x10), recopiées du relevé.
        assert_eq!(
            box_slates(27, 4, 0x233),
            crate::system_scene::text::HELP_SLATES
        );
        assert_eq!(
            box_slates(10, 2, 0x221),
            crate::system_scene::text::label_slates(0)
        );
    }

    #[test]
    fn slots_follow_each_other_and_reopen_in_place() {
        let mut vram = vec![0u8; 0x20000];
        let mut layer = TextLayer::new(97, 30, 0x3C1, 13);
        layer.set_box(TextBox {
            x: 12,
            y: 138,
            width: 216,
            height: 48,
        });
        layer.open_next(&mut vram);
        layer.set_box(TextBox {
            x: 200,
            y: 96,
            width: 40,
            height: 48,
        });
        layer.open_next(&mut vram);
        assert_eq!(layer.slots[2].as_ref().map(|s| s.tile), Some(0x3EA));
        layer.clear_page(&mut vram);
        assert_eq!(layer.slots[2].as_ref().map(|s| s.tile), Some(0x3EA));
        assert!(layer.close_last() && layer.close_last() && !layer.close_last());
    }
}
