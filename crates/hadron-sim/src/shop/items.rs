//! La boutique d'objets (`ItemShopRun`, `ItemShopStep`) : des boîtes-surprises de dioramas
//! `[CRA][code lu ; CONFIRMÉ EXP-073]`.
//!
//! Image : huit boîtes sur deux étagères. La croix promène le curseur (la grille boucle), A sur
//! une boîte pose la question *Buy / Never Mind* ; acheter tire au sort le diorama caché dedans,
//! puis la boîte s'ouvre dans la vitrine 3D (elle se redresse, s'anime, l'écran blanchit, le
//! diorama apparaît). B sort de la boutique.
//!
//! Les états (le premier mot du contexte) : 0 entrée, 1 la grille, 2 la question, 3 refus,
//! 4 fondu vers l'ouverture, 5 l'ouverture, 6 retour à la grille, 7 sortie, 8 fin.

use super::{MESSAGE_TOURS, REPEAT, fade, keys, sounds};
use crate::Rand;
use crate::adventure::Pad;
use crate::garage::{Fade, Pick};
use crate::movie::brightness_step;

/// Les cases de la grille (deux rangées de quatre).
pub const BOXES: usize = 8;

/// Les voisins de chaque case (tables `0x021563C0` à `0x021563D8`) : haut et bas changent de
/// rangée, gauche et droite bouclent dans la rangée.
const VERTICAL: [u8; BOXES] = [4, 5, 6, 7, 0, 1, 2, 3];
const RIGHT: [u8; BOXES] = [1, 2, 3, 0, 5, 6, 7, 4];
const LEFT: [u8; BOXES] = [3, 0, 1, 2, 7, 4, 5, 6];

/// Une ligne de la table des dioramas à tirer (`0x020BBB0C`, 0x38 lignes de 8 octets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DioramaChance {
    /// Le genre de boîte (1, 2, 4, 8, 0x10), le masque des classes de longueur du nom, le poids, le diorama.
    pub kind: u8,
    pub name_class: u8,
    pub weight: u8,
    pub name: String,
}

/// `DioramaDrawFromBox` : parmi les lignes du genre `kind` permises à la longueur du nom (`name_class`,
/// octet de partie +0x28), un tirage `RandNext(somme des poids) + 1` parcourt les poids ; sans
/// ligne choisie, la première de la table.
pub fn draw_diorama(table: &[DioramaChance], kind: u8, name_class: u8, rand: &mut Rand) -> String {
    let allowed = |c: &&DioramaChance| c.kind == kind && c.name_class & name_class != 0;
    let total: u32 = table
        .iter()
        .filter(allowed)
        .map(|c| u32::from(c.weight))
        .sum();
    let mut left = i32::from(rand.draw(total)) + 1;
    for c in table.iter().filter(allowed) {
        if left <= i32::from(c.weight) {
            return c.name.clone();
        }
        left -= i32::from(c.weight);
    }
    table.first().map(|c| c.name.clone()).unwrap_or_default()
}

/// Les tours de l'ouverture dans la vitrine, les mêmes pour les cinq boîtes `[CRA][CONFIRMÉ
/// EXP-073 : les deux ouvertures du film boutique-dioramas ; les cinq fichiers :
/// `every_diorama_box_opens_in_the_same_time`]` : le redressement de la boîte (mouvement
/// 0x800, `RotTweenStart` de 0x14) finit à son 11ᵉ pas, ses animations (`itm.nsbca`…) à leur
/// 60ᵉ pas.
pub const BOX_MOTION_STEPS: u32 = 11;
pub const BOX_ANIM_STEPS: u32 = 60;

/// Les fondus de la vitrine (table `0x020AFEDC`, `BoxOpenFadeStart`) : la luminosité A seule,
/// n° 1 de 0 à +16 en 10 tours, n° 2 de +16 à 0 en 30 tours `[CRA][code lu]`.
fn box_fade(n: u8) -> Fade {
    let (duration, start, target) = if n == 1 {
        (10, 0, 0x10000)
    } else {
        (30, 0x10000, 0)
    };
    Fade {
        active: true,
        value: start,
        time: 0,
        duration,
        start,
        target,
        end: None,
    }
}

/// Le rappel de fin d'un fondu de la vitrine (table `0x020AFEDC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hook {
    /// Fondu n° 1 (au blanc, 10 tours) : `BoxOpenSkip`.
    Reveal,
    /// Fondu n° 2 (retour du blanc, 30 tours) : `BoxOpenSetReady`.
    Ready,
}

/// L'ouverture d'une boîte dans la vitrine (`BoxOpen*`, modes du présentoir `+0x1900`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoxOpen {
    /// Le mode (0 au repos, 1 le redressement, 2 l'animation, 3 et 4 l'attente, 5 le blanc,
    /// 6 le diorama montré, 7 le retour du blanc), le minuteur (`+0x1908`), prête (`+0x1904`).
    pub mode: i32,
    pub timer: i32,
    pub ready: bool,
    /// Le fondu en cours et son rappel.
    fade: Option<(Fade, Hook)>,
    /// La luminosité A que la vitrine a écrite à ce tour (début d'un fondu, chacun de ses
    /// pas, l'éclair de `BoxOpenSkip`), s'il y en a une.
    pub written_a: Option<i8>,
    motion: u32,
    anim: u32,
    /// Le diorama montré à la place de la boîte (mode 6).
    pub revealed: bool,
}

impl BoxOpen {
    /// `BoxOpenStart` : au repos, la boîte se redresse (mode 1).
    fn start(&mut self) {
        if self.mode == 0 {
            self.mode = 1;
            self.motion = 0;
        }
    }

    /// `BoxOpenFadeStart(n)` : le fondu posé, sa première valeur écrite tout de suite.
    fn start_fade(&mut self, n: u8, hook: Hook) {
        let fade = box_fade(n);
        self.written_a = Some(fade.brightness() as i8);
        self.fade = Some((fade, hook));
    }

    /// `BoxOpenSkip` : hors des modes 6 et 7, le diorama montré, le blanc (son 0x15).
    fn skip(&mut self, sounds: &mut Vec<u8>) {
        if self.mode != 6 && self.mode != 7 {
            self.revealed = true;
            sounds.push(0x15);
            self.timer = 0;
            self.mode = 6;
            // `SetBrightnessA(0x10)` : l'éclair blanc.
            self.written_a = Some(16);
        }
    }

    /// `HubSceneUpdate` pendant l'ouverture : le fondu, puis le mode (`RoboViewerRunMode`),
    /// puis un pas du mouvement et des animations.
    fn update(&mut self, sounds: &mut Vec<u8>) {
        if let Some((fade, hook)) = &mut self.fade {
            let over = fade.step();
            self.written_a = Some(fade.brightness() as i8);
            if over {
                let hook = *hook;
                self.fade = None;
                match hook {
                    Hook::Reveal => self.skip(sounds),
                    Hook::Ready => self.ready = true,
                }
            }
        }
        match self.mode {
            1 if self.motion >= BOX_MOTION_STEPS => {
                self.mode = 2;
                self.anim = 0;
                sounds.push(0x17);
            }
            2 if self.anim >= BOX_ANIM_STEPS => {
                self.mode = 3;
                self.timer = 0;
                sounds.push(0x23);
            }
            3 => {
                self.timer += 1;
                if self.timer > 40 {
                    self.mode = 4;
                    self.timer = 0;
                }
            }
            4 => {
                self.timer += 1;
                if self.timer > 20 {
                    self.mode = 5;
                    self.start_fade(1, Hook::Reveal);
                }
            }
            6 => {
                self.timer += 1;
                if self.timer > 10 {
                    self.mode = 7;
                    self.start_fade(2, Hook::Ready);
                }
            }
            _ => {}
        }
        match self.mode {
            1 => self.motion += 1,
            2 => self.anim += 1,
            _ => {}
        }
    }
}

/// Ce que la boutique demande à la partie à ce tour : une boîte achetée, le diorama tiré.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bought {
    pub price: u32,
    pub diorama: String,
}

/// La boutique en cours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemShop {
    pub state: u8,
    /// La case du curseur (`+0x5489`), la réponse (`+0x548A` : 0 *Buy*).
    pub cursor: u8,
    pub answer: u8,
    pub wait: u16,
    /// Les luminosités : moteur B (la scène, `+8`) et moteur A (l'objet du haut, `+8`).
    pub bright_b: i8,
    pub bright_a: i8,
    pub frames: u8,
    /// Les tours de la scène (`+4`) : la période 2 du fondu de l'achat.
    pub tick: u32,
    pub dirty: bool,
    /// Le genre de boîte de chaque case (1 à 5 ; 0 vendue) et son prix.
    pub boxes: [u8; BOXES],
    pub prices: [u32; BOXES],
    pub money: u32,
    /// La classe de longueur du nom du joueur (octet de partie +0x28) et la table des dioramas.
    pub name_class: u8,
    pub table: Vec<DioramaChance>,
    pub viewer: BoxOpen,
    /// A appuyée sur le diorama montré (`+0x5488` bit 1) : le fondu de sortie de l'ouverture.
    leaving_box: bool,
    pub sounds: Vec<u8>,
    pub bought: Option<Bought>,
    /// `ItemShopShowBox` à ce tour (un déplacement du curseur, la fin d'une ouverture) : la
    /// boîte de la case posée dans la vitrine.
    pub box_shown: bool,
    /// Amélioration PC (13.6) : ce que la souris désigne (une case ou une réponse : `Entry`, la
    /// molette), pris au tour.
    pub picked: Option<Pick>,
}

impl ItemShop {
    /// La boutique ouverte, au noir (`ItemShopInit`).
    pub fn new(
        boxes: [u8; BOXES],
        prices: [u32; BOXES],
        money: u32,
        name_class: u8,
        table: Vec<DioramaChance>,
    ) -> Self {
        Self {
            state: 0,
            cursor: 0,
            answer: 0,
            wait: 0,
            bright_b: -16,
            bright_a: -16,
            frames: 0,
            tick: 0,
            dirty: true,
            boxes,
            prices,
            money,
            name_class,
            table,
            viewer: BoxOpen::default(),
            leaving_box: false,
            sounds: Vec::new(),
            bought: None,
            box_shown: false,
            picked: None,
        }
    }

    fn cursor_box(&self) -> u8 {
        self.boxes[usize::from(self.cursor)]
    }

    fn cursor_price(&self) -> u32 {
        self.prices[usize::from(self.cursor)]
    }

    /// Un tour : la manette, la durée du tour, le générateur ; vrai à la fin (la carte revient).
    pub fn tour(&mut self, pad: &mut Pad, frames: u8, rand: &mut Rand) -> bool {
        self.begin(frames);
        self.finish(pad, rand)
    }

    /// Le début du tour, jusqu'à l'appel d'`ItemShopStep` : les compteurs, la durée,
    /// `ItemShopFadeStep` (le moteur A à l'entrée et à la sortie).
    pub fn begin(&mut self, frames: u8) {
        self.sounds.clear();
        self.bought = None;
        self.box_shown = false;
        self.viewer.written_a = None;
        self.tick += 1;
        self.frames = frames;
        match self.state {
            0 => {
                fade(&mut self.bright_a, 0, 1);
            }
            7 => {
                fade(&mut self.bright_a, -16, 1);
            }
            _ => {}
        }
    }

    /// La fin du tour : `ItemShopStep`, puis le dessin (la vitrine, à chaque tour) ; vrai à la
    /// fin de la boutique.
    pub fn finish(&mut self, pad: &mut Pad, rand: &mut Rand) -> bool {
        if let Some(pick) = self.picked.take() {
            self.pick(pick, pad);
        }
        if self.step(pad, rand) {
            return true;
        }
        self.viewer.update(&mut self.sounds);
        false
    }

    /// La souris (13.6) : ce qu'elle désigne est choisi ; déjà choisi, A.
    fn pick(&mut self, pick: Pick, pad: &mut Pad) {
        let cursor = i32::from(self.cursor);
        match (self.state, pick) {
            (1, Pick::Entry(k)) if k == cursor => pad.pressed |= keys::A,
            (1, Pick::Entry(k)) if (0..BOXES as i32).contains(&k) => self.move_to(k as u8),
            (1, Pick::Step(by)) => self.move_to((cursor + by).rem_euclid(BOXES as i32) as u8),
            (2, Pick::Entry(k)) if k == i32::from(self.answer) => pad.pressed |= keys::A,
            (2, Pick::Entry(_) | Pick::Step(_)) => {
                self.answer ^= 1;
                self.sounds.push(sounds::MOVE);
            }
            _ => {}
        }
    }

    /// `ItemShopStep`.
    fn step(&mut self, pad: &mut Pad, rand: &mut Rand) -> bool {
        match self.state {
            0 => {
                if fade(&mut self.bright_b, 0, 1) {
                    self.state = 1;
                }
            }
            1 => match self.list_step(pad) {
                1 => self.state = 2,
                2 => self.state = 7,
                3 => self.state = 3,
                _ => {}
            },
            2 => match self.question_step(pad, rand) {
                1 => self.state = 4,
                2 => self.state = 1,
                _ => {}
            },
            3 => {
                let old = self.wait;
                self.wait += 1;
                if old >= MESSAGE_TOURS {
                    self.wait = 0;
                    self.dirty = true;
                    self.state = 1;
                }
            }
            4 => {
                if brightness_step(&mut self.bright_b, self.tick, -10, 2, 1) {
                    self.viewer.start();
                    self.state = 5;
                }
            }
            5 => {
                if self.open_step(pad) {
                    self.state = 6;
                }
            }
            6 => {
                self.wait = 0;
                self.box_shown = true;
                self.state = 1;
            }
            7 => {
                if fade(&mut self.bright_b, -16, self.frames as i8) {
                    self.state = 8;
                }
            }
            _ => return true,
        }
        false
    }

    fn arrow(pad: &mut Pad, key: u16) -> bool {
        pad.pressed & key != 0 || pad.repeat(key, REPEAT.0, REPEAT.1)
    }

    fn move_to(&mut self, to: u8) {
        self.cursor = to;
        self.dirty = true;
        self.box_shown = true;
        self.sounds.push(sounds::MOVE);
    }

    /// `ItemShopListStep` (état 1) : 1 la question, 2 la sortie, 3 le refus.
    fn list_step(&mut self, pad: &mut Pad) -> u8 {
        fade(&mut self.bright_b, 0, 2);
        fade(&mut self.bright_a, 0, 2);
        let from = usize::from(self.cursor);
        // Haut d'abord, sinon bas ; puis droite d'abord, sinon gauche.
        if Self::arrow(pad, keys::UP) || Self::arrow(pad, keys::DOWN) {
            self.move_to(VERTICAL[from]);
        }
        if Self::arrow(pad, keys::RIGHT) {
            self.move_to(RIGHT[from]);
        } else if Self::arrow(pad, keys::LEFT) {
            self.move_to(LEFT[from]);
        }
        if pad.pressed & keys::A != 0 {
            if self.cursor_box() == 0 {
                self.sounds.push(sounds::REFUSED);
                return 0;
            }
            self.dirty = true;
            if self.cursor_price() <= self.money {
                self.answer = 0;
                self.sounds.push(sounds::OK);
                return 1;
            }
            self.sounds.push(sounds::REFUSED);
            return 3;
        }
        if pad.pressed & keys::B != 0 {
            self.sounds.push(sounds::BACK);
            return 2;
        }
        0
    }

    /// `ItemShopQuestionStep` (état 2) : 1 l'achat, 2 *Never Mind* ou B.
    fn question_step(&mut self, pad: &Pad, rand: &mut Rand) -> u8 {
        if pad.pressed & (keys::UP | keys::DOWN) != 0 {
            self.answer ^= 1;
            self.sounds.push(sounds::MOVE);
        }
        if pad.pressed & keys::A == 0 {
            if pad.pressed & keys::B != 0 {
                self.dirty = true;
                self.sounds.push(sounds::BACK);
                return 2;
            }
            return 0;
        }
        self.dirty = true;
        if self.answer != 0 {
            self.sounds.push(sounds::BACK);
            return 2;
        }
        let price = self.cursor_price();
        self.money = self.money.saturating_sub(price);
        self.sounds.push(sounds::BUY_BOX);
        // `ItemShopGiveDiorama` : genre de boîte 1 à 5 → masque 1, 2, 4, 8, 0x10.
        let kind = self.cursor_box();
        let diorama = if kind == 0 {
            String::new()
        } else {
            draw_diorama(&self.table, 1 << (kind - 1), self.name_class, rand)
        };
        self.boxes[usize::from(self.cursor)] = 0;
        self.bought = Some(Bought { price, diorama });
        1
    }

    /// `ItemShopOpenBox` (état 5) : vrai quand l'ouverture se referme.
    fn open_step(&mut self, pad: &Pad) -> bool {
        if self.viewer.mode != 7 {
            if pad.pressed & keys::A != 0 {
                self.viewer.skip(&mut self.sounds);
            }
            return false;
        }
        if !self.viewer.ready {
            return false;
        }
        if pad.pressed & keys::A != 0 {
            self.leaving_box = true;
        }
        if self.leaving_box && brightness_step(&mut self.bright_a, self.tick, -16, 1, 1) {
            // La vitrine rouverte sur la boîte suivante, l'ouverture remise à zéro.
            self.viewer = BoxOpen::default();
            self.leaving_box = false;
            self.dirty = true;
            return true;
        }
        false
    }
}
