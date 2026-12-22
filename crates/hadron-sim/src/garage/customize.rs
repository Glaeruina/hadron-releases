//! *Customize* : la liste des pièces d'un genre (EXP-067, Garage, G2 partie c).
//!
//! Image : un meuble à tiroirs. Chaque tiroir (onglet) range au plus cinq pièces d'une même
//! famille ; la liste ne défile pas, le curseur va d'une ligne à l'autre de l'écran, et le
//! Garage retient cette ligne dans son état (8 + ligne). Fiche :
//! `docs/re/systems/garage-customize.md`.
//!
//! Ici : le catalogue d'un genre tel que la liste le voit, la liste (`PartTabList`), la lecture
//! de la croix (`PartListInputRow0` … `Row4`) et du stylet (`GarageCusTouchEvent`), qui rendent
//! un code d'action ; le Garage l'exécute (`GaragePartListRunAction`).

use super::{Pick, Touch};
use crate::adventure::{Pad, keys};

/// Les genres des cinq emplacements (catégories des fiches) : corps, gun, bombe, pod, jambes.
pub const SLOT_GENRES: [u32; 5] = [5, 8, 9, 10, 11];

/// La répétition des menus (`PadMenuUp` … : premier coup à 28 images, puis toutes les 8).
const REPEAT: (u16, u16) = (8, 20);

/// Les codes d'action (`GaragePartListRunAction`).
pub mod act {
    pub const NONE: u32 = 0x7B;
    pub const CONFIRM: u32 = 0x7C;
    pub const BACK: u32 = 0x7D;
    pub const ROW_UP: u32 = 0x7E;
    pub const ROW_DOWN: u32 = 0x7F;
    /// Onglet précédent, suivant : répété (sans boucle), puis pressé (en boucle).
    pub const TAB_PREV: u32 = 0x80;
    pub const TAB_NEXT: u32 = 0x81;
    pub const TAB_PREV_WRAP: u32 = 0x84;
    pub const TAB_NEXT_WRAP: u32 = 0x85;
    /// Une ligne, un onglet touchés au stylet.
    pub const TOUCH_ROW: u32 = 0x86;
    pub const TOUCH_PAGE: u32 = 0x87;
    /// L (*Polish*, G5), R (*Test Fire*, G3), X (sans effet dans la liste).
    pub const POLISH: u32 = 0x8C;
    pub const TEST_FIRE: u32 = 0x8D;
    pub const X: u32 = 0x8E;
}

/// Une ligne du catalogue d'un genre (fiches de 0x14 octets du programme ; drapeaux de la
/// table des pièces possédées).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogLine {
    /// Le groupe (`PartOrderClass`, 1 à 20 ; l'onglet), le premier mot de la fiche.
    pub group: u32,
    /// Les drapeaux de possession (`PartFlags`) : bit 0 vue (listée), bit 1 possédée.
    pub flags: u8,
    /// Les attributs de la fiche (`PartCatalogAttrFlags`, `+0x10`), croisés par le critère de
    /// *Random Select*.
    pub attr: u32,
    /// La taille compressée du modèle « hi » montré pour cette ligne : le sien si elle est
    /// possédée, sinon celui de remplacement du genre (`SP_05`, `gun999`…).
    pub size: u32,
    /// La taille compressée de son archive de salissure (`…_HD.lz`), 0 sans archive.
    pub dirt: u32,
    /// Les octets que ses textures salies envoient par la file des grosses copies vers la VRAM
    /// (`EndRoboQueuePartLevelTexture` : les texels de chaque texture de l'archive de
    /// salissure, plus 512 de palette) `[CRA][code lu ; CONFIRMÉ EXP-067 G4 c]`.
    pub vram: u32,
    /// La taille du corps (`perform/body +0x24`, 20.12), qui règle son cadrage ; 0 hors des
    /// corps.
    pub body_size: i32,
    /// Le nom de sa fiche (`SP_07`, `gun008`…), le 2ᵉ mot de la fiche du catalogue.
    pub file: String,
    /// Son rang de saleté, 0 à 3 (la saleté de la partie, `part_dirt_overall` borné à 1 à 4).
    pub tier: i32,
    /// Ses niveaux de saleté (sa case de la partie : 7 pour un corps, 2 pour des jambes, 1
    /// sinon), que lit et réécrit *Polish Robo* (G5).
    pub levels: Vec<u8>,
    /// Un corps : ce que *Polish Robo* lit dans sa fiche `perform/body`.
    pub polish: Option<super::polish::BodySheet>,
    /// Refusée par le filtre des pièces des règles d'un combat (`PartAllowMaskIsAllowed`) :
    /// toujours listée sous son nom si elle est possédée, mais inutilisable
    /// (`PartInfo.forbidden`).
    pub forbidden: bool,
}

impl CatalogLine {
    /// Listée dans le Garage (`PartListCountInGroup(…, 1, …)`) : vue, groupe valide.
    fn listed(&self) -> bool {
        self.flags & 1 != 0 && (1..=20).contains(&self.group)
    }

    /// Possédée (`PartInfoHasFlagBit1`) et utilisable (`PartInfoIsUsable` : bits 0 et 1, et
    /// permise par le filtre des pièces, `PartInfoFill`) `[CRA][code lu]`.
    pub fn owned(&self) -> bool {
        self.flags & 3 == 3 && !self.forbidden
    }
}

/// Le catalogue d'un genre, dans l'ordre du programme.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotCatalog {
    pub lines: Vec<CatalogLine>,
}

impl SlotCatalog {
    /// Les groupes non vides, dans l'ordre (`PartListGroupCount`, `PartListNthGroup…`).
    fn groups(&self) -> Vec<u32> {
        let mut groups: Vec<u32> = self
            .lines
            .iter()
            .filter(|l| l.listed())
            .map(|l| l.group)
            .collect();
        groups.sort_unstable();
        groups.dedup();
        groups
    }

    /// Les lignes du catalogue de l'onglet `tab` (à partir de 1), dans l'ordre du catalogue.
    pub fn tab_lines(&self, tab: i32) -> Vec<usize> {
        let Some(&group) = self.groups().get((tab - 1) as usize) else {
            return Vec::new();
        };
        (0..self.lines.len())
            .filter(|&k| self.lines[k].listed() && self.lines[k].group == group)
            .collect()
    }

    /// L'onglet (à partir de 1) et la ligne de la pièce `line` (`PartListFindGroupPosition`).
    pub fn position(&self, line: usize) -> (i32, i32) {
        let groups = self.groups();
        let Some(tab) = groups.iter().position(|&g| g == self.lines[line].group) else {
            return (1, 0);
        };
        let tab = tab as i32 + 1;
        let row = self
            .tab_lines(tab)
            .iter()
            .position(|&k| k == line)
            .unwrap_or(0);
        (tab, row as i32)
    }

    /// `PartRandomPick(genre, 3, critère)` sans le tirage : les lignes candidates (possédées,
    /// un attribut du critère), dans l'ordre.
    pub fn random_candidates(&self, rule: u32) -> Vec<usize> {
        (0..self.lines.len())
            .filter(|&k| self.lines[k].owned() && self.lines[k].attr & rule != 0)
            .collect()
    }
}

/// Les 8 tiroirs de *Load / Save Garage Data* vus comme un catalogue : 2 groupes (les pages)
/// de 4 lignes, toutes listées (EXP-067, G4).
pub static DATA_CATALOG: std::sync::LazyLock<SlotCatalog> =
    std::sync::LazyLock::new(|| SlotCatalog {
        lines: (0..8)
            .map(|k| CatalogLine {
                group: 1 + k / 4,
                flags: 1,
                ..CatalogLine::default()
            })
            .collect(),
    });

/// Ce que la souris a fait d'une liste ([`PartList::pick`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Nothing,
    /// La ligne courante, désignée encore : A.
    Confirm,
    /// Une autre ligne ; vrai si l'onglet a changé.
    Moved(bool),
}

/// La liste des pièces (`PartTabList`, `GarageScene + 0x50`) : ce que le carnet relève.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartList {
    /// L'emplacement (`+0`) : 0 corps … 4 jambes.
    pub slot: usize,
    /// Fenêtre compacte (`+0x10`) : l'en-tête du groupe sur la première ligne (corps, guns).
    pub compact: bool,
    pub tab_count: i32,
    /// L'onglet, à partir de 1 (`+0x18`).
    pub tab: i32,
    pub item_count: i32,
    pub row: i32,
}

impl PartList {
    /// `PartListSetup…` : la liste du genre `slot`, sur la pièce portée `equipped` (sa ligne du
    /// catalogue).
    pub fn setup(slot: usize, catalog: &SlotCatalog, equipped: usize) -> Self {
        let (tab, row) = catalog.position(equipped);
        Self {
            slot,
            compact: slot < 2,
            tab_count: catalog.groups().len() as i32,
            tab,
            item_count: catalog.tab_lines(tab).len() as i32,
            row,
        }
    }

    /// La liste des tiroirs (`GarageJobOpenLoadList`, `…SaveList`) : genre 6 (*Load*) ou 7
    /// (*Save*), 2 pages de 4 lignes, page 1, ligne 0.
    pub fn data(kind: u8) -> Self {
        Self {
            slot: usize::from(kind),
            compact: false,
            tab_count: 2,
            tab: 1,
            item_count: 4,
            row: 0,
        }
    }

    /// Les neuf premiers mots de `PartTabList`, comme la ligne `L` du carnet.
    pub fn words(&self) -> [i64; 9] {
        if self.slot >= 6 {
            return [
                self.slot as i64,
                0x7FFF,
                0,
                0,
                0,
                i64::from(self.tab_count),
                i64::from(self.tab),
                i64::from(self.item_count),
                i64::from(self.row),
            ];
        }
        [
            self.slot as i64,
            i64::from(SLOT_GENRES[self.slot]),
            1,
            1,
            i64::from(self.compact),
            i64::from(self.tab_count),
            i64::from(self.tab),
            i64::from(self.item_count),
            i64::from(self.row),
        ]
    }

    /// L'état du Garage pour la ligne courante : 8 + ligne (9 + ligne en fenêtre compacte).
    pub fn state(&self) -> i32 {
        8 + i32::from(self.compact) + self.row
    }

    /// La ligne du catalogue choisie.
    pub fn line(&self, catalog: &SlotCatalog) -> Option<usize> {
        catalog.tab_lines(self.tab).get(self.row as usize).copied()
    }

    /// `PartListTabSelectPrev` / `Next` (`wrap` : en boucle) ou `PartListSelectTab` (`to`) :
    /// l'onglet changé, la ligne ramenée à la dernière s'il a moins de pièces ; faux sans
    /// changement.
    fn go_tab(&mut self, catalog: &SlotCatalog, to: i32) -> bool {
        if to == self.tab {
            return false;
        }
        let count = catalog.tab_lines(to).len() as i32;
        if count < self.item_count && count - 1 < self.row {
            self.row = count - 1;
        }
        self.tab = to;
        self.item_count = count;
        true
    }

    /// Amélioration PC (13.6) : la ligne voisine dans toute la catégorie, en boucle ; au bout d'un
    /// onglet, le bout de l'onglet voisin. Vrai si l'onglet a changé.
    pub fn step_whole(&mut self, catalog: &SlotCatalog, by: i32) -> bool {
        let row = self.row + by;
        if (0..self.item_count).contains(&row) {
            self.row = row;
            return false;
        }
        let changed = self.go_tab(catalog, (self.tab - 1 + by).rem_euclid(self.tab_count) + 1);
        self.row = if by > 0 { 0 } else { self.item_count - 1 };
        changed
    }

    /// Amélioration PC (13.6) : droit sur la ligne `line` du catalogue. Vrai si l'onglet a changé.
    pub fn go_line(&mut self, catalog: &SlotCatalog, line: usize) -> bool {
        let (tab, row) = catalog.position(line);
        let changed = self.go_tab(catalog, tab);
        self.row = row;
        changed
    }

    /// Amélioration PC (13.6) : haut et bas dans toute la catégorie, pressés ou tenus
    /// ([`Self::step_whole`]) ; `None` si ce tour ne les concerne pas, sinon vrai si l'onglet a
    /// changé.
    pub fn whole_input(&mut self, catalog: &SlotCatalog, pad: &mut Pad) -> Option<bool> {
        let (delay, step) = REPEAT;
        let hit = |pad: &mut Pad, key: u16| pad.pressed & key != 0 || pad.repeat(key, delay, step);
        let by = if hit(pad, keys::UP) {
            -1
        } else if hit(pad, keys::DOWN) {
            1
        } else {
            return None;
        };
        Some(self.step_whole(catalog, by))
    }

    /// Amélioration PC (13.6) : ce que la souris désigne dans la liste.
    pub fn pick(&mut self, catalog: &SlotCatalog, pick: Pick) -> Picked {
        match pick {
            Pick::Line(line) if self.line(catalog) == Some(line) => Picked::Confirm,
            Pick::Line(line) if line < catalog.lines.len() => {
                Picked::Moved(self.go_line(catalog, line))
            }
            Pick::Step(by) => Picked::Moved(
                (0..by.abs()).fold(false, |tab, _| self.step_whole(catalog, by.signum()) || tab),
            ),
            _ => Picked::Nothing,
        }
    }

    /// `PartListTabSelectPrev(wrap)`.
    pub fn tab_prev(&mut self, catalog: &SlotCatalog, wrap: bool) -> bool {
        if self.tab_count < 2 || (self.tab < 2 && !wrap) {
            return false;
        }
        let to = if self.tab < 2 {
            self.tab_count
        } else {
            self.tab - 1
        };
        self.go_tab(catalog, to)
    }

    /// `PartListTabSelectNext(wrap)`.
    pub fn tab_next(&mut self, catalog: &SlotCatalog, wrap: bool) -> bool {
        if self.tab_count < 2 || (self.tab >= self.tab_count && !wrap) {
            return false;
        }
        let to = if self.tab < self.tab_count {
            self.tab + 1
        } else {
            1
        };
        self.go_tab(catalog, to)
    }

    /// `PartListSelectTab(to)` (la barre des onglets).
    pub fn select_tab(&mut self, catalog: &SlotCatalog, to: i32) -> bool {
        self.go_tab(catalog, to)
    }

    /// `PartListInputRow0` … `Row4` : la croix lue sur la ligne `k` de l'écran (état − 8) ;
    /// rend le code d'action et change la ligne. Rien si le stylet est posé.
    pub fn input(&mut self, k: i32, pad: &mut Pad, touch_down: bool) -> u32 {
        if touch_down {
            return act::NONE;
        }
        let (delay, step) = REPEAT;
        let n = self.item_count;
        let up_repeat =
            |pad: &mut Pad| pad.pressed & keys::UP != 0 || pad.repeat(keys::UP, delay, step);
        let down_repeat =
            |pad: &mut Pad| pad.pressed & keys::DOWN != 0 || pad.repeat(keys::DOWN, delay, step);
        // Le haut, puis le bas : chaque ligne a ses règles.
        let vertical = match k {
            0 => {
                if pad.pressed & keys::UP != 0 {
                    // Haut pressé : à la dernière ligne.
                    Some(if n > 1 {
                        self.row = n - 1;
                        act::ROW_UP
                    } else {
                        act::NONE
                    })
                } else if down_repeat(pad) {
                    Some(if n > 1 {
                        self.row += 1;
                        act::ROW_DOWN
                    } else {
                        act::NONE
                    })
                } else {
                    None
                }
            }
            1 if pad.held & keys::UP != 0 => Some(if !self.compact {
                if up_repeat(pad) {
                    self.row -= 1;
                    act::ROW_UP
                } else {
                    act::NONE
                }
            } else if pad.pressed & keys::UP != 0 && n > 1 {
                self.row = n - 1;
                act::ROW_UP
            } else {
                act::NONE
            }),
            1 => {
                // Ligne 1 : `PadMenuDown` d'abord, puis s'il reste une ligne ; sinon le retour
                // en haut sur un appui neuf seulement.
                if down_repeat(pad) {
                    let m = if self.compact { 1 } else { 2 };
                    Some(if m < n {
                        self.row += 1;
                        act::ROW_DOWN
                    } else if pad.pressed & keys::DOWN != 0 {
                        self.row = 0;
                        act::ROW_DOWN
                    } else {
                        act::NONE
                    })
                } else {
                    None
                }
            }
            _ => {
                if up_repeat(pad) {
                    self.row -= 1;
                    Some(act::ROW_UP)
                } else {
                    self.down(k, n, pad)
                }
            }
        };
        if let Some(code) = vertical {
            return code;
        }
        // Puis gauche, droite, et les boutons (pressés).
        let left = pad.pressed & keys::LEFT != 0 || pad.repeat(keys::LEFT, delay, step);
        if left {
            return if pad.pressed & keys::LEFT != 0 {
                act::TAB_PREV_WRAP
            } else {
                act::TAB_PREV
            };
        }
        let right = pad.pressed & keys::RIGHT != 0 || pad.repeat(keys::RIGHT, delay, step);
        if right {
            return if pad.pressed & keys::RIGHT != 0 {
                act::TAB_NEXT_WRAP
            } else {
                act::TAB_NEXT
            };
        }
        for (key, code) in [
            (keys::A, act::CONFIRM),
            (keys::B, act::BACK),
            (keys::L, act::POLISH),
            (keys::R, act::TEST_FIRE),
            (keys::X, act::X),
        ] {
            if pad.pressed & key != 0 {
                return code;
            }
        }
        act::NONE
    }

    /// Le bas tenu, lignes 2 à 4 : une ligne plus bas s'il en reste (répétée), sinon retour à
    /// la ligne 0 sur un appui neuf ; `None` si le bas n'est pas tenu.
    fn down(&mut self, k: i32, n: i32, pad: &mut Pad) -> Option<u32> {
        if pad.held & keys::DOWN == 0 {
            return None;
        }
        let m = if self.compact { k } else { k + 1 };
        Some(if m < n {
            if pad.pressed & keys::DOWN != 0 || pad.repeat(keys::DOWN, REPEAT.0, REPEAT.1) {
                self.row += 1;
                act::ROW_DOWN
            } else {
                act::NONE
            }
        } else if pad.pressed & keys::DOWN != 0 {
            self.row = 0;
            act::ROW_DOWN
        } else {
            act::NONE
        })
    }
}

/// La répétition du stylet tenu (`TouchHoldRepeat`, `GarageScene + 0x2C`) : les flèches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TouchRepeat {
    /// 0 repos, 1 délai, 2 intervalle, 3 coup.
    pub state: u8,
    pub hit: bool,
    pub delay: i32,
    pub interval: i32,
    /// La zone tenue : 1 flèche gauche, 2 flèche droite.
    pub zone: u8,
}

impl TouchRepeat {
    /// `TouchHoldRepeatUpdate`, à chaque tour (délai 20 et intervalle 8 des menus, divisés par
    /// les images du tour).
    pub fn update(&mut self, touch: Touch, frames: i32) {
        if touch.down {
            match self.state {
                1 => {
                    self.delay += 1;
                    if 20 / frames.max(1) < self.delay {
                        self.state = 2;
                        self.interval = 0;
                    }
                }
                2 => {
                    self.interval += 1;
                    if 8 / frames.max(1) < self.interval {
                        self.state = 3;
                        self.hit = true;
                    }
                }
                3 => {
                    self.state = 2;
                    self.hit = false;
                    self.interval = 0;
                }
                _ => {}
            }
        } else if touch.was_down {
            *self = Self::default();
        }
    }

    /// `TouchHoldRepeatStart(zone)`.
    pub(crate) fn start(&mut self, zone: u8) {
        self.zone = zone;
        self.state = 1;
        self.delay = 0;
        self.interval = 0;
    }

    /// `TouchHoldRepeatReleaseIf(zone)`.
    pub(crate) fn release_if(&mut self, zone: u8) {
        if self.zone == zone {
            *self = Self::default();
        }
    }

    /// `TouchHoldRepeatHitBy(zone)` : un coup de la répétition, pour cette zone.
    pub(crate) fn hit_by(&self, zone: u8) -> bool {
        self.hit && self.zone == zone
    }
}

/// `(x, y)` dans le rectangle `[cx + l, cx + r) × [cy + t, cy + b)` (`TouchPointInRectFx`).
pub(crate) fn inside(
    touch: Touch,
    (cx, cy): (i32, i32),
    (l, t, r, b): (i32, i32, i32, i32),
) -> bool {
    (cx + l..cx + r).contains(&touch.x) && (cy + t..cy + b).contains(&touch.y)
}

/// Les places des sprites de l'écran (`GarageCus…Init`) : *Back*, *Confirm*, *Polish*, l'icône
/// du coin (*Test Fire*).
const BACK_AT: (i32, i32) = (128, 178);
const CONFIRM_AT: (i32, i32) = (208, 178);
const POLISH_AT: (i32, i32) = (40, 178);
const CORNER_AT: (i32, i32) = (224, 10);

impl PartList {
    /// `GarageCusTouchEvent` : le code de l'action touchée, et la ligne ou l'onglet touché.
    pub fn touch_event(&self, touch: Touch, repeat: &mut TouchRepeat) -> (u32, i32) {
        let pressed = touch.pressed();
        let button = (-28, -10, 28, 10);
        if pressed && inside(touch, BACK_AT, button) {
            return (act::BACK, 0);
        }
        if pressed && inside(touch, CONFIRM_AT, button) {
            return (act::CONFIRM, 0);
        }
        if let Some(tab) = self.page_bar(touch) {
            return (act::TOUCH_PAGE, tab);
        }
        if pressed {
            // `PartListTouchedRow` : 176 × 24 autour de chaque cadre montré.
            let first = i32::from(self.compact);
            for frame in first..self.item_count + first {
                if inside(touch, (128, 36 + 28 * frame), (-88, -12, 88, 12)) {
                    return (act::TOUCH_ROW, frame - first);
                }
            }
        }
        match self.arrows(touch, repeat) {
            2 => return (act::TAB_PREV_WRAP, 0),
            4 => return (act::TAB_PREV, 0),
            3 => return (act::TAB_NEXT_WRAP, 0),
            5 => return (act::TAB_NEXT, 0),
            _ => {}
        }
        if pressed && inside(touch, POLISH_AT, (-32, -10, 32, 10)) {
            return (act::POLISH, 0);
        }
        if pressed && inside(touch, CORNER_AT, (-32, -8, 32, 8)) {
            return (act::TEST_FIRE, 0);
        }
        (act::NONE, 0)
    }

    /// `GaragePageBarTouchedIndex` : l'onglet touché (posé ou tenu) sur la barre, autre que le
    /// courant (32 pixels dès x = 8 × courant ; les autres 8), y de 0 à 24.
    fn page_bar(&self, touch: Touch) -> Option<i32> {
        if !touch.down || self.tab_count < 2 {
            return None;
        }
        let cur = self.tab;
        let at = |x0: i32, w: i32| inside(touch, (x0, 0), (0, 0, w, 24));
        if at(8 * cur, 32) {
            return None;
        }
        if let Some(i) = (0..cur - 1).find(|&i| at(8 * (i + 1), 8)) {
            return Some(i + 1);
        }
        (0..self.tab_count - cur)
            .find(|&i| at(8 * (cur + 4 + i), 8))
            .map(|i| cur + i + 1)
    }

    /// `GarageTouchPageArrows` : 2 et 3 au toucher (gauche, droite ; la répétition lancée), 4 et
    /// 5 aux coups de la répétition, 1 sinon.
    fn arrows(&self, touch: Touch, repeat: &mut TouchRepeat) -> u8 {
        if self.tab_count < 2 || !touch.down {
            return 1;
        }
        let dy = (touch.y - 92).abs();
        if dy > 32 {
            repeat.release_if(1);
            repeat.release_if(2);
            return 1;
        }
        let pressed = touch.pressed();
        if dy <= touch.x && touch.x < 32 {
            if pressed {
                repeat.start(1);
                return 2;
            }
            return if repeat.hit && repeat.zone == 1 { 4 } else { 1 };
        }
        repeat.release_if(1);
        if 224 <= touch.x && touch.x < 256 - dy {
            if pressed {
                repeat.start(2);
                return 3;
            }
            return if repeat.hit && repeat.zone == 2 { 5 } else { 1 };
        }
        repeat.release_if(2);
        1
    }
}
