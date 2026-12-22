//! Les grands textes animés de l'écran du haut : « READY », « 3, 2, 1 », « LAUNCH! », « KO »
//! (Phase 9, EXP-042) `[CRA][code lu, CONFIRMÉ EXP-042]`.
//!
//! Image : une rangée de flip-books ([`CellAnimation`]) posés sur la table du HUD, un par
//! séquence de `battle/2d_up/cell.NANR`, plus celui du KO (`cell3.NANR`). Le jeu en allume
//! certains à des moments précis (`HudStartAnim`) ; à chaque tour, il colle dans l'OAM la page
//! ouverte des flip-books allumés (`HudDrawAnims`), puis leur fait tourner les pages
//! (`HudDraw`).

use hadron_formats::{AnimationBank, CellBank};

use crate::cell_anim::CellAnimation;
use crate::hud2d::{Oam, affine_matrices};

/// La vitesse donnée à chaque texte allumé : 2,0, deux images de 1/60 s par tour
/// (`AnimCellSetSpeed(objet, 0x2000)`).
const SPEED: i32 = 0x2000;

/// Le centre du dessin : la place d'une page est comptée depuis (128, 98) (`HudDrawAnims` :
/// `x + 0x80`, `y + 0x62`).
const CENTER: (i32, i32) = (128, 98);

/// Ce que le KO ajoute au n° de tuile de chacun de ses OBJ : ses tuiles sont copiées à la
/// tuile `0x11C` (octet `0x2380`) des sprites du haut, par-dessus celles de READY.
pub const KO_TILE: u16 = 0x11C;

/// Ce que `HudStartAnim(H, n)` (`0x020FEDCC`) allume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// n = 0 : « READY » rouge et bleu glissent depuis les bords ; le compte attend, hors de
    /// l'écran. Au 90ᵉ tour de l'intro du lancement.
    Ready,
    /// n = 2 : le compte « 3, 2, 1, LAUNCH! » part (page 1 de `count_shoot`), « READY » saute
    /// à sa page 0x17 (en place). Au passage à la phase du canon.
    Countdown,
    /// n = 4 : « KO », au passage en phase 6 (sauf modes 6 et 13). Le jeu met aussi en file la
    /// copie de ses tuiles ([`KO_TILE`]).
    Ko,
    /// n = 5 : « TIME UP » (modes chronométrés).
    TimeUp,
    /// n = 6 : « START Back » (partie d'entraînement, mode 2).
    StartBack,
}

/// Les textes animés du haut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banners {
    /// Un lecteur par séquence de `cell.NANR` (le n° du lecteur = celui de la séquence).
    pub objects: Vec<CellAnimation>,
    /// Le lecteur du KO (séquence 0 de `cell3.NANR`).
    pub ko: CellAnimation,
}

impl Banners {
    /// Tous les lecteurs posés sur leur première page, éteints.
    pub fn new(top: &AnimationBank, ko: &AnimationBank) -> Self {
        let objects = top.sequences.iter().map(CellAnimation::new).collect();
        let ko = ko
            .sequences
            .first()
            .map(CellAnimation::new)
            .expect("cell3.NANR a une séquence");
        Self { objects, ko }
    }

    /// Tous les lecteurs remis à leur première page, éteints (nouveau combat).
    pub fn rewind(&mut self) {
        self.objects.iter_mut().for_each(CellAnimation::rewind);
        self.ko.rewind();
    }

    /// `HudStartAnim` : allume les lecteurs du texte `cue` à la vitesse 2,0, et, pour le
    /// compte, les place plus loin dans leur séquence (`0x0209D31C`).
    pub fn start(&mut self, cue: Cue) {
        let mut light = |i: usize| {
            if let Some(o) = self.objects.get_mut(i) {
                o.start(SPEED);
            }
        };
        match cue {
            Cue::Ready | Cue::Countdown => (1..=3).for_each(&mut light),
            Cue::TimeUp => light(6),
            Cue::StartBack => light(7),
            Cue::Ko => self.ko.start(SPEED),
        }
        if cue == Cue::Countdown {
            for (i, page) in [(1, 1), (2, 0x17), (3, 0x17)] {
                if let Some(o) = self.objects.get_mut(i) {
                    o.set_frame(page);
                }
            }
        }
    }

    /// `HudDrawAnims` (`0x021003F0`, le premier collage du tour) : pour chaque lecteur allumé,
    /// dans l'ordre, ses deux matrices ([`affine_matrices`]), l'inverse rangée dans un groupe,
    /// puis sa page collée en OBJ double taille par la directe ([`Oam::draw_cell_matrix`]) :
    /// - le lecteur 0 (`CellAnime0`) prend un groupe mais ne se dessine pas ;
    /// - le lecteur 1 (le compte) prend en plus un groupe pour sa matrice **directe** (un
    ///   second dessin dans un tampon à part, dont seules les places, identiques, sont
    ///   recopiées : rien de visible, un groupe occupé `[CONFIRMÉ EXP-042]`) ;
    /// - le KO, à la fin, range deux fois la même inverse et dessine avec la seconde ; ses
    ///   tuiles sont décalées de [`KO_TILE`].
    pub fn draw(&self, oam: &mut Oam, cells: &CellBank, ko_cells: &CellBank) {
        let place = |o: &CellAnimation| {
            let p = o.placement;
            let (inverse, direct) = affine_matrices(p.rotation, p.scale_x, p.scale_y);
            // Les places, ramenées à 16 bits signés comme le code (`lsl 16` puis `asr 16`).
            let x = i32::from((i32::from(p.x) + CENTER.0) as i16);
            let y = i32::from((i32::from(p.y) + CENTER.1) as i16);
            (inverse, direct, x, y)
        };
        for (i, o) in self.objects.iter().enumerate() {
            if !o.active {
                continue;
            }
            let (inverse, direct, x, y) = place(o);
            let group = oam.add_group(inverse);
            if i == 0 {
                continue;
            }
            if let Some(cell) = cells.cells.get(usize::from(o.placement.cell)) {
                oam.draw_cell_matrix(cell, x, y, direct, group);
            }
            if i == 1 {
                oam.add_group(direct);
            }
        }
        if self.ko.active {
            let (inverse, direct, x, y) = place(&self.ko);
            oam.add_group(inverse);
            let group = oam.add_group(inverse);
            if let Some(cell) = ko_cells.cells.get(usize::from(self.ko.placement.cell)) {
                for k in oam.draw_cell_matrix(cell, x, y, direct, group) {
                    let a2 = &mut oam.entries[k][2];
                    *a2 = (*a2 & !0x3FF) | ((*a2 & 0x3FF).wrapping_add(KO_TILE) & 0x3FF);
                }
            }
        }
    }

    /// La fin de `HudDraw` (`0x02100744`), après les collages : chaque lecteur sauf le 0 tourne
    /// ses pages, puis le KO (`AnimCellAdvance`). (Le jeu saute les premiers quand le 3ᵉ
    /// argument de `HudDraw` vaut 0x12 ou 0x13 `[INCONNU : jamais vu]`.)
    pub fn tick(&mut self) {
        for o in self.objects.iter_mut().skip(1) {
            o.tick();
        }
        self.ko.tick();
    }
}
