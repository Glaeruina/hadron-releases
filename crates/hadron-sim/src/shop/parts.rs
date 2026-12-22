//! La boutique de pièces (`PartsShopRun`, `PartsShopStep`) `[CRA][code lu ; CONFIRMÉ EXP-073]`.
//!
//! Image : six rayons sur deux étagères (corps, guns, bombes, pods, jambes, arènes). La croix
//! promène le curseur d'un rayon à l'autre, A ouvre la liste du rayon (quatre lignes à la fois,
//! qui défilent) ; A sur une pièce pas encore possédée pose la question *Buy / Never Mind*.
//! R lance *Test Fire* (essayer la pièce au combat). B recule d'un cran.
//!
//! Les états (`+0`) : 0 entrée, 1 les rayons, 2 ouverture d'un rayon, 3 la liste, 4 retour aux
//! rayons, 5 la question, 6 achat (transitoire), 7 vers *Test Fire*, 8 refus, 9 achat fait,
//! 10 sortie, 11 fin.

use super::{MESSAGE_TOURS, REPEAT, double, fade, keys, sounds};
use crate::adventure::Pad;
use crate::garage::Pick;

/// Les rayons, dans l'ordre des étagères.
pub const SHELVES: usize = 6;
/// Le rayon des jambes.
pub const LEGS_SHELF: u8 = 4;
/// Le rayon des arènes : ni *Test Fire*, ni dessin de la pièce.
pub const STAGE_SHELF: u8 = 5;
/// Le genre de fiche de chaque rayon (`PartInfoGetByName`) : corps, gun, bombe, pod, jambes, arène.
pub const SHELF_GENRES: [u32; SHELVES] = [5, 8, 9, 10, 0xB, 0xC];
/// Les lignes visibles d'une liste.
pub const VISIBLE: u8 = 4;

/// Les voisins de chaque rayon (tables `0x021564A4` à `0x021564BC`) : la grille de 3 × 2 boucle.
const LEFT: [u8; SHELVES] = [2, 0, 1, 5, 3, 4];
const RIGHT: [u8; SHELVES] = [1, 2, 0, 4, 5, 3];
const VERTICAL: [u8; SHELVES] = [3, 4, 5, 0, 1, 2];

/// Une ligne d'un rayon : une pièce en vente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Le nom de fiche (`gun024`, `stage002`…).
    pub name: String,
    pub price: u32,
    /// Possédée (bit 1 des drapeaux) : en gris, A sans effet.
    pub owned: bool,
    /// Vue (bit 3) : sans étiquette *NEW*.
    pub seen: bool,
}

/// Ce que la boutique demande à la partie à ce tour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deal {
    /// Une pièce achetée (`OwnedPartsAddByName(genre, nom, 1)`, `SaveMoneySpend(prix)`).
    Bought {
        genre: u32,
        name: String,
        price: u32,
    },
    /// Une pièce marquée vue (`PartMarkSeenByName`).
    Seen { genre: u32, name: String },
}

/// La boutique quittée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    /// B aux rayons : retour à la carte.
    Leave,
    /// R dans une liste : *Test Fire* avec la pièce de la ligne ; la place à reprendre au retour.
    TestFire {
        shelf: u8,
        cursor: u8,
        top: u8,
        lines: u8,
        /// Les lignes du rayon parcourues (gardées avec la place, `+0x37` de l'argument).
        visited: [bool; 32],
        genre: u32,
        name: String,
    },
}

/// Les pièces de l'essai (`PartsShopToTestFire` : noms en `0x021580D4` à `0x021580FC`, ov003) :
/// corps, gun, bombe, pod, jambes, arène ; la pièce de la ligne prend la place de celle de son
/// rayon `[CRA][code lu]`.
pub const TEST_FIRE_PARTS: [&str; SHELVES] =
    ["SP_05", "gun999", "bomb999", "pod999", "leg999", "stage018"];

impl Exit {
    /// Les six pièces de l'essai d'une sortie vers *Test Fire* (`None` : retour à la carte).
    pub fn test_parts(&self) -> Option<[String; SHELVES]> {
        let Exit::TestFire { shelf, name, .. } = self else {
            return None;
        };
        let mut parts = TEST_FIRE_PARTS.map(str::to_owned);
        parts[usize::from(*shelf).min(SHELVES - 1)].clone_from(name);
        Some(parts)
    }
}

/// La boutique en cours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartsShop {
    pub state: u8,
    /// Le rayon (`+0x5479`), la ligne du curseur (`+0x547A`), la première ligne visible
    /// (`+0x5483`), le nombre de lignes visibles (`+0x5482`), la réponse (`+0x547B` : 0 *Buy*).
    pub shelf: u8,
    pub cursor: u8,
    pub top: u8,
    pub lines: u8,
    pub answer: u8,
    /// Le compteur des messages (`+6`).
    pub wait: u16,
    /// Les luminosités : moteur B (la scène, `+8`) et moteur A (l'objet du haut, `+8`).
    pub bright_b: i8,
    pub bright_a: i8,
    /// La durée du tour en images (`+0x54F0`).
    pub frames: u8,
    /// Le texte du bas à réécrire (`+0x5478` bit 0) : remis à faux par le dessin.
    pub dirty: bool,
    /// Les lignes de chaque rayon (le rayon des arènes : seulement celles déjà jouées).
    pub shelves: [Vec<Line>; SHELVES],
    pub money: u32,
    /// Les lignes du rayon ouvert parcourues (`+0x54CA`) : marquées vues au retour aux rayons.
    pub visited: [bool; 32],
    /// La pièce de la ligne déjà possédée (`+0x54A4`, relue à chaque mouvement).
    pub line_owned: bool,
    /// Les sons et les marchés de ce tour.
    pub sounds: Vec<u8>,
    pub deals: Vec<Deal>,
    /// La sortie choisie à la fin du fondu (états 7, 10), rendue au tour suivant (état 11).
    leaving: Option<Exit>,
    /// Amélioration PC (13.6) : ce que la souris désigne (un rayon ou une réponse : `Entry`, une
    /// ligne de la liste : `Line`, la molette), pris au tour.
    pub picked: Option<Pick>,
}

impl PartsShop {
    /// La boutique ouverte, au noir (`PartsShopInit`), avec ses rayons et l'argent du joueur.
    pub fn new(shelves: [Vec<Line>; SHELVES], money: u32) -> Self {
        Self {
            state: 0,
            shelf: 0,
            cursor: 0,
            top: 0,
            lines: 0,
            answer: 0,
            wait: 0,
            bright_b: -16,
            bright_a: -16,
            frames: 0,
            dirty: true,
            shelves,
            money,
            visited: [false; 32],
            line_owned: false,
            sounds: Vec::new(),
            deals: Vec::new(),
            leaving: None,
            picked: None,
        }
    }

    /// Le nombre de lignes du rayon courant.
    fn count(&self) -> usize {
        self.shelves[usize::from(self.shelf)].len()
    }

    /// La ligne sous le curseur (haut + curseur).
    fn line_index(&self) -> usize {
        usize::from(self.top) + usize::from(self.cursor)
    }

    fn line(&self) -> Option<&Line> {
        self.shelves[usize::from(self.shelf)].get(self.line_index())
    }

    /// `PartsShopLoadLinePart` : la ligne relue (possédée ?).
    fn load_line(&mut self) {
        self.line_owned = self.line().is_some_and(|l| l.owned);
    }

    /// `PartsShopMarkSeen` : la ligne quittée notée parcourue.
    fn mark_visited(&mut self) {
        let i = self.line_index();
        if let Some(v) = self.visited.get_mut(i) {
            *v = true;
        }
    }

    /// `PartsShopCanAfford`.
    fn can_afford(&self) -> bool {
        self.line().is_some_and(|l| l.price <= self.money)
    }

    /// Un tour : la manette (lue à la fin du tour d'avant) et la durée du tour en images.
    pub fn tour(&mut self, pad: &mut Pad, frames: u8) -> Option<Exit> {
        self.sounds.clear();
        self.deals.clear();
        self.frames = frames;
        self.fade_a();
        if let Some(pick) = self.picked.take() {
            self.pick(pick, pad);
        }
        self.step(pad)
    }

    /// La souris (13.6) : ce qu'elle désigne est choisi ; déjà choisi, A.
    fn pick(&mut self, pick: Pick, pad: &mut Pad) {
        let (line, count) = (self.line_index(), self.count());
        match (self.state, pick) {
            (1, Pick::Entry(k)) if k == i32::from(self.shelf) => pad.pressed |= keys::A,
            (1, Pick::Entry(k)) if (0..SHELVES as i32).contains(&k) => self.move_shelf(k as u8),
            (1, Pick::Step(by)) => {
                let to = (i32::from(self.shelf) + by).rem_euclid(SHELVES as i32);
                self.move_shelf(to as u8);
            }
            (3, Pick::Line(k)) if k == line => pad.pressed |= keys::A,
            (3, Pick::Line(k)) if k < count => self.go_line(k),
            (3, Pick::Step(by)) if count > 1 => {
                self.go_line((line as i32 + by).rem_euclid(count as i32) as usize);
            }
            (5, Pick::Entry(k)) if k == i32::from(self.answer) => pad.pressed |= keys::A,
            (5, Pick::Entry(_) | Pick::Step(_)) => {
                self.answer ^= 1;
                self.sounds.push(sounds::MOVE);
            }
            _ => {}
        }
    }

    /// Droit sur la ligne `line` du rayon, la fenêtre de la liste bougée au plus court.
    fn go_line(&mut self, line: usize) {
        self.move_line(|s| {
            let last = usize::from(s.lines).saturating_sub(1);
            let top = usize::from(s.top).clamp(line.saturating_sub(last), line);
            (s.top, s.cursor) = (top as u8, (line - top) as u8);
        });
    }

    /// `PartsShopFadeStep` : le fondu du moteur A selon l'état.
    fn fade_a(&mut self) {
        let raw = self.frames as i8;
        let (target, step) = match self.state {
            0 => (0, raw),
            1 => (0, double(self.frames)),
            2 | 4 => (-16, double(self.frames)),
            3 | 5 | 6 => (0, raw),
            7 | 10 => (-16, raw),
            _ => return,
        };
        fade(&mut self.bright_a, target, step);
    }

    /// `PartsShopStep`.
    fn step(&mut self, pad: &mut Pad) -> Option<Exit> {
        match self.state {
            0 => {
                if fade(&mut self.bright_b, 0, 1) {
                    self.state = 1;
                }
            }
            1 => match self.shelves_step(pad) {
                1 => self.state = 2,
                2 => self.state = 10,
                _ => {}
            },
            2 => {
                if fade(&mut self.bright_b, -16, double(self.frames)) {
                    self.open_shelf();
                    self.state = 3;
                }
            }
            3 => match self.list_step(pad) {
                1 => self.state = 5,
                2 => self.state = 4,
                3 => self.state = 7,
                _ => {}
            },
            4 => {
                if fade(&mut self.bright_b, -16, double(self.frames)) {
                    self.close_shelf();
                    self.state = 1;
                }
            }
            5 => match self.question_step(pad) {
                1 if !self.can_afford() => self.state = 8,
                1 => {
                    self.buy();
                    self.state = 9;
                }
                2 => self.state = 3,
                _ => {}
            },
            7 => {
                if fade(&mut self.bright_b, -16, self.frames as i8) {
                    self.state = 11;
                    self.leaving = Some(self.test_fire());
                }
            }
            8 => {
                let old = self.wait;
                self.wait += 1;
                if old >= MESSAGE_TOURS {
                    self.wait = 0;
                    self.dirty = true;
                    self.state = 5;
                }
            }
            9 => {
                let old = self.wait;
                self.wait += 1;
                if old >= MESSAGE_TOURS || pad.pressed & keys::A != 0 {
                    self.wait = 0;
                    self.state = 3;
                }
            }
            10 => {
                if fade(&mut self.bright_b, -16, self.frames as i8) {
                    self.state = 11;
                    self.leaving = Some(Exit::Leave);
                }
            }
            // La fin : la boucle s'arrête à ce tour.
            11 => return self.leaving.take(),
            // 6 : l'achat passe par cet état dans le même tour.
            _ => {}
        }
        None
    }

    /// Une flèche appuyée ou répétée (`PadKeyRepeat` seulement si elle n'est pas appuyée).
    fn arrow(pad: &mut Pad, key: u16) -> bool {
        pad.pressed & key != 0 || pad.repeat(key, REPEAT.0, REPEAT.1)
    }

    /// `PartsShopShelvesStep` (état 1) : 1 un rayon ouvert, 2 la sortie.
    fn shelves_step(&mut self, pad: &mut Pad) -> u8 {
        fade(&mut self.bright_b, 0, double(self.frames));
        let from = usize::from(self.shelf);
        // Haut d'abord, sinon bas ; puis gauche d'abord, sinon droite, chacun depuis le rayon de
        // départ du tour ; chaque mouvement : texte réécrit, son 9.
        if Self::arrow(pad, keys::UP) || Self::arrow(pad, keys::DOWN) {
            self.move_shelf(VERTICAL[from]);
        }
        if Self::arrow(pad, keys::LEFT) {
            self.move_shelf(LEFT[from]);
        } else if Self::arrow(pad, keys::RIGHT) {
            self.move_shelf(RIGHT[from]);
        }
        if pad.pressed & keys::A != 0 {
            if self.count() != 0 {
                self.sounds.push(sounds::OK);
                return 1;
            }
            self.sounds.push(sounds::EMPTY);
        }
        if pad.pressed & keys::B != 0 {
            self.sounds.push(sounds::BACK);
            return 2;
        }
        0
    }

    /// Un mouvement du curseur des rayons.
    fn move_shelf(&mut self, to: u8) {
        self.shelf = to;
        self.dirty = true;
        self.sounds.push(sounds::MOVE);
    }

    /// `PartsShopListStep` (état 3) : 1 la question, 2 retour aux rayons, 3 *Test Fire*.
    fn list_step(&mut self, pad: &mut Pad) -> u8 {
        fade(&mut self.bright_b, 0, double(self.frames));
        let count = self.count();
        if pad.pressed & keys::UP == 0 && !pad.repeat(keys::UP, REPEAT.0, REPEAT.1) {
            if Self::arrow(pad, keys::DOWN) {
                if self.cursor + 1 < self.lines {
                    self.move_line(|s| s.cursor += 1);
                } else if usize::from(self.top) + usize::from(VISIBLE) < count {
                    self.move_line(|s| s.top += 1);
                } else if pad.pressed & keys::DOWN != 0 && count > 1 {
                    self.move_line(|s| {
                        s.cursor = 0;
                        s.top = 0;
                    });
                }
            }
        } else if self.cursor != 0 {
            self.move_line(|s| s.cursor -= 1);
        } else if self.top != 0 {
            self.move_line(|s| s.top -= 1);
        } else if pad.pressed & keys::UP != 0 && count > 1 {
            let top = count.saturating_sub(usize::from(VISIBLE)) as u8;
            self.move_line(|s| {
                s.cursor = s.lines - 1;
                s.top = top;
            });
        }
        if pad.pressed & keys::A == 0 {
            if pad.pressed & keys::R != 0 && count != 0 {
                if self.shelf != STAGE_SHELF {
                    self.sounds.push(sounds::OK);
                    return 3;
                }
            } else if pad.pressed & keys::B != 0 {
                self.mark_visited();
                self.sounds.push(sounds::BACK);
                return 2;
            }
        } else {
            if count == 0 {
                self.sounds.push(sounds::BACK);
                return 2;
            }
            if !self.line_owned {
                self.answer = 0;
                self.dirty = true;
                self.sounds.push(sounds::OK);
                return 1;
            }
        }
        0
    }

    /// Un mouvement dans la liste : la ligne quittée notée, le mouvement, la ligne relue, son 9.
    fn move_line(&mut self, change: impl FnOnce(&mut Self)) {
        self.mark_visited();
        change(self);
        self.dirty = true;
        self.load_line();
        self.sounds.push(sounds::MOVE);
    }

    /// `PartsShopQuestionStep` (état 5) : 1 *Buy*, 2 *Never Mind* ou B.
    fn question_step(&mut self, pad: &Pad) -> u8 {
        fade(&mut self.bright_b, 0, double(self.frames));
        if pad.pressed & (keys::UP | keys::DOWN) != 0 {
            self.answer ^= 1;
            self.sounds.push(sounds::MOVE);
        }
        if pad.pressed & keys::A != 0 {
            self.dirty = true;
            if self.answer == 0 {
                self.sounds.push(if self.can_afford() {
                    sounds::BUY_PART
                } else {
                    sounds::REFUSED
                });
                return 1;
            }
            self.sounds.push(sounds::BACK);
            return 2;
        }
        if pad.pressed & keys::B != 0 {
            self.dirty = true;
            self.sounds.push(sounds::BACK);
            return 2;
        }
        0
    }

    /// `PartsShopBuy` : la pièce possédée, l'argent payé (borné à 0), la ligne relue.
    fn buy(&mut self) {
        let genre = SHELF_GENRES[usize::from(self.shelf)];
        let i = self.line_index();
        let Some(line) = self.shelves[usize::from(self.shelf)].get_mut(i) else {
            return;
        };
        line.owned = true;
        let (name, price) = (line.name.clone(), line.price);
        self.money = self.money.saturating_sub(price);
        self.deals.push(Deal::Bought { genre, name, price });
        self.load_line();
    }

    /// `PartsShopOpenShelf` : 4 lignes au plus, curseur et haut à 0, parcours remis à zéro.
    fn open_shelf(&mut self) {
        self.dirty = true;
        self.lines = self.count().min(usize::from(VISIBLE)) as u8;
        self.top = 0;
        self.cursor = 0;
        self.answer = 0;
        self.load_line();
        self.visited = [false; 32];
    }

    /// `PartsShopResumeAfterTestFire` (depuis `PartsShopInit`, l'argument `+0x32` à 2) : le rayon
    /// gardé ouvert (`PartsShopOpenShelf`), puis la ligne, le haut, le nombre de lignes et les
    /// lignes parcourues remis, l'état 3 ; la ligne gardée est relue (« possédée ») `[CRA][code
    /// lu ; CONFIRMÉ EXP-073 : film boutique-testfire, image 2 100, « You already have this! »]`.
    pub fn resume(&mut self, exit: &Exit) {
        let Exit::TestFire {
            shelf,
            cursor,
            top,
            lines,
            visited,
            ..
        } = exit
        else {
            return;
        };
        self.shelf = *shelf;
        self.open_shelf();
        (self.cursor, self.top, self.lines) = (*cursor, *top, *lines);
        self.load_line();
        self.state = 3;
        self.visited = *visited;
    }

    /// `PartsShopCloseShelf` : les rayons rouverts, les lignes parcourues marquées vues.
    fn close_shelf(&mut self) {
        self.dirty = true;
        let genre = SHELF_GENRES[usize::from(self.shelf)];
        let shelf = usize::from(self.shelf);
        for (i, visited) in self.visited.iter().enumerate() {
            if !visited {
                continue;
            }
            if let Some(line) = self.shelves[shelf].get_mut(i)
                && !line.seen
            {
                line.seen = true;
                self.deals.push(Deal::Seen {
                    genre,
                    name: line.name.clone(),
                });
            }
        }
    }

    /// `PartsShopToTestFire` : la place gardée et la pièce de la ligne.
    fn test_fire(&self) -> Exit {
        Exit::TestFire {
            shelf: self.shelf,
            cursor: self.cursor,
            top: self.top,
            lines: self.lines,
            visited: self.visited,
            genre: SHELF_GENRES[usize::from(self.shelf)],
            name: self.line().map(|l| l.name.clone()).unwrap_or_default(),
        }
    }
}
