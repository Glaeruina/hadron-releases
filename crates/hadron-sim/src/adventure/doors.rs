//! Les cellules animées de la carte et les portes (EXP-072, étape 12.3 c2) `[CRA][code lu ;
//! CONFIRMÉ EXP-072]`.
//!
//! Image : des portes coulissantes. Chacune joue une petite animation de la carte (ses
//! battants) ; fermée, elle pose des murs dans la grille ; un personnage qui entre dans sa zone,
//! ou qui se tient contre elle, l'ouvre : les murs tombent aussitôt et l'animation s'ouvre ;
//! personne : elle se referme (l'animation à l'envers) et les murs reviennent.

use super::{Field, HIT_RECTS};
use crate::cell_anim::{CellPlayer, CellSequence};

/// Une cellule animée de la carte (une séquence de `anim.NANR`, `CellAnimSet` +0x1F4) : sa
/// séquence, son lecteur (vitesse 2,0, `AnimCellSetSpeedAll`), et la translation (pixels) de
/// chaque page, d'où le jeu lit sa place (`+0x44`, `+0x46`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapCell {
    pub sequence: CellSequence,
    pub player: CellPlayer,
    pub offsets: Vec<(i32, i32)>,
    /// Le mot de commande des scripts (`+0x1F8 + 4 n` du contexte de carte) : bits 0 et 1
    /// l'état (2 : jouer jusqu'à la page cible), 2 à 4 le mode, 5 à 12 la page où sauter, 13 à
    /// 20 la page cible, 21 un saut demandé, 22 le script attend la fin.
    pub control: u32,
    /// L'attribut de l'utilisateur de la cellule de chaque page (le NCER) : son octet 0, le son
    /// de la page lue à l'endroit ; l'octet 1, à l'envers (`AnimCellFrameSePlay`).
    pub sounds: Vec<u32>,
}

/// La table des sons des pages de cellules (`0x020B13BC`, 19 entrées : le son commun, −1 :
/// aucun) `[CRA][lu dans la ROM]`.
const PAGE_SOUNDS: [i8; 19] = [
    -1, 41, 46, 42, 43, 53, 44, 45, 46, 47, 48, -1, 49, -1, 50, 51, -1, 52, 53,
];

impl MapCell {
    /// Une cellule au départ (`CellAnimArrayCreate`) : sa première page, allumée, sauf une
    /// séquence jouée une fois (mode 1).
    pub fn new(sequence: CellSequence, offsets: Vec<(i32, i32)>) -> Self {
        let mut player = CellPlayer::started(0x2000);
        player.active = sequence.mode != 1;
        Self {
            sequence,
            player,
            offsets,
            control: 0,
            sounds: Vec::new(),
        }
    }

    /// `AnimCellJumpToPage` : la page `page`, temps nul, **si elle existe** ; une page hors de la
    /// séquence (255 : le −1 d'un `CellObjSet` qui ne saute pas) ne change ni la page ni le
    /// temps (`AnimCellPageAt`) `[CRA][code lu ; CONFIRMÉ EXP-073]` (la porte de l'armoire de
    /// `player_room`, image 3 858 : page 1, comme la mémoire des fonds relevée).
    fn jump(&mut self, page: i32) {
        if (0..=self.last()).contains(&page) {
            self.player.page = page;
            self.player.time = 0;
        }
    }

    /// La page en cours, et la dernière.
    fn page(&self) -> i32 {
        self.player.page
    }
    fn last(&self) -> i32 {
        self.sequence.durations.len() as i32 - 1
    }

    /// La place de la cellule (pixels) : la translation de sa page en cours.
    fn place(&self) -> (i32, i32) {
        self.offsets
            .get(self.player.page.max(0) as usize)
            .copied()
            .unwrap_or_default()
    }
}

/// Une porte (`AdvDoor`, 0x3C octets, 10 au plus, `D + 0xE44`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Door {
    /// Ouverte (`+4`), déclenchée ce tour (`+8`), forcée (`+0xC`, `DoorForce`).
    pub open: bool,
    pub triggered: bool,
    pub forced: bool,
    /// La cellule qu'elle joue (`+0x10`).
    pub cell: usize,
    /// Le genre (`+0x38`, 0 à 6) et ses deux rectangles, en cases depuis la place de la
    /// cellule : les murs (`+0x18`) et la zone de déclenchement (`+0x28`).
    pub kind: i32,
    pub wall: [i32; 4],
    pub zone: [i32; 4],
}

/// Les deux rectangles de chaque genre de porte (murs, zone), table `0x02156AA4` de l'overlay
/// 3 (`AdvDoorKindRects`) `[CRA][lu dans la ROM]`.
pub const DOOR_KINDS: [[[i32; 4]; 2]; 7] = [
    [[0, 0, 4, 4], [0, -5, 4, 12]],
    [[0, 0, 8, 6], [0, 0, 8, 9]],
    [[0, 0, 8, 4], [0, 0, 8, 7]],
    [[0, 0, 4, 4], [0, -6, 4, 13]],
    [[0, 0, 6, 4], [0, 0, 6, 7]],
    [[0, 2, 4, 2], [-1, -1, 5, 10]],
    [[0, 8, 3, 4], [0, 0, 4, 12]],
];

impl Door {
    /// `AdvDoorCreate` : une porte fermée, non forcée, du genre `kind`, sur la cellule `cell`.
    pub fn new(kind: i32, cell: usize) -> Self {
        let [wall, zone] = DOOR_KINDS[kind.clamp(0, 6) as usize];
        Self {
            cell,
            kind,
            wall,
            zone,
            ..Self::default()
        }
    }
}

impl Field {
    /// La place (en cases) de la cellule d'une porte.
    fn door_cell(&self, d: &Door) -> (i32, i32) {
        let (x, y) = self.cells.get(d.cell).map_or((0, 0), MapCell::place);
        (x >> 3, y >> 3)
    }

    /// La place (pixels) de la cellule d'une porte.
    pub fn door_place(&self, d: &Door) -> (i32, i32) {
        self.cells.get(d.cell).map_or((0, 0), MapCell::place)
    }

    /// Vrai si la cellule de la porte est au bout de son sens : la dernière page ouverte, la
    /// première fermée.
    fn door_at_end(&self, d: &Door) -> bool {
        self.cells.get(d.cell).is_some_and(|c| {
            if d.open {
                c.page() == c.last()
            } else {
                c.page() == 0
            }
        })
    }

    /// `AdvDoorSetCollision` : l'état de la porte retenu, ses cases de murs posées dans la
    /// grille (1 fermée, 0 ouverte).
    pub(super) fn door_set_collision(&mut self, n: usize, open: bool) {
        let d = self.doors[n];
        let (cx, cy) = self.door_cell(&d);
        self.doors[n].open = open;
        let [wx, wy, ww, wh] = d.wall;
        for j in 0..wh {
            for i in 0..ww {
                self.grid
                    .set_cell(cx + wx + i, cy + wy + j, u16::from(!open));
            }
        }
    }

    /// `AdvDoorsCheckActor` : les portes que le personnage en (x, y) (`fx32`) déclenche : dans
    /// la zone d'une porte libre (ou toute porte forcée ouverte), tourné vers le haut, ou
    /// contre la porte selon sa boîte (genre 5 : sans ce test) ; jamais au tour où il arrive
    /// sur sa cible (`+0x80`).
    pub(super) fn doors_check_actor(&mut self, i: usize) {
        let a = &self.actors[i];
        let (px, py) = (a.x >> 15, a.y >> 15);
        let (facing, rect, arrived) = (a.facing, a.rect.min(3), a.arrived);
        for n in 0..self.doors.len() {
            let d = self.doors[n];
            let at_end = self.door_at_end(&d);
            if d.forced && at_end {
                continue;
            }
            let (cx, cy) = self.door_cell(&d);
            let (zx, zy) = (d.zone[0] + cx, d.zone[1] + cy);
            let inside =
                !d.forced && zx < px && px < zx + d.zone[2] && zy <= py && py < zy + d.zone[3];
            if !(inside || (d.forced && d.open)) || arrived {
                continue;
            }
            if facing == 3 || d.kind == 5 {
                self.doors[n].triggered = true;
                continue;
            }
            let [hx, hy, hw, hh] = HIT_RECTS[rect];
            let bx = px + hx - 2;
            let by = py + hy - 4;
            let (wx, wy) = (d.wall[0] + cx, d.wall[1] + cy);
            let across = (bx <= wx && wx <= bx + hw) || (wx <= bx && bx <= wx + d.wall[2]);
            let along = (by < wy && by + hh < wy) || (wy < by && by < wy + d.wall[3]);
            if (across && along) || by <= wy {
                self.doors[n].triggered = true;
            }
        }
    }

    /// `AdvDoorsAnimate` (avec les murs) : une porte déclenchée s'ouvre (sa cellule jouée en
    /// avant, les murs ôtés aussitôt) ; une porte libre ouverte, sans personne, se referme
    /// (la cellule en aller-retour, les murs remis), une fois sa cellule arrêtée.
    pub(super) fn doors_animate(&mut self) {
        for n in 0..self.doors.len() {
            let d = self.doors[n];
            let Some(cell) = self.cells.get(d.cell) else {
                continue;
            };
            if cell.player.active {
                continue;
            }
            let at_end = self.door_at_end(&d);
            if !d.triggered {
                if (!d.forced || !d.open) && (d.open || (d.forced && !at_end)) {
                    let c = &mut self.cells[d.cell].player;
                    c.forced_mode = 3;
                    c.active = true;
                    self.door_set_collision(n, false);
                }
            } else if !d.open || !at_end {
                let c = &mut self.cells[d.cell].player;
                c.forced_mode = 0;
                c.active = true;
                self.door_set_collision(n, true);
            } else {
                self.door_set_collision(n, true);
            }
        }
    }

    /// Le pas 5 du changement de carte : les murs de chaque porte selon son état, les
    /// déclenchements effacés, puis `AdvDoorsInitAtPos` : une porte dont la zone contient le
    /// joueur (ou forcée ouverte) est posée ouverte, sur sa dernière page ; les autres fermées,
    /// sur leur première ; toutes les cellules de portes éteintes.
    pub(super) fn doors_enter(&mut self) {
        for n in 0..self.doors.len() {
            let open = self.doors[n].open;
            self.door_set_collision(n, open);
            self.doors[n].triggered = false;
        }
        // La place du personnage du n° rangé (`g_mapStoredPlayer`), dans la table de la carte
        // chargée : une case vide (0, 0) s'il n'y en a pas autant.
        let (px, py) = self
            .actors
            .get(self.stored_player)
            .map_or((0, 0), |a| (a.x >> 15, a.y >> 15));
        self.doors_init_at(px, py);
    }

    /// `AdvDoorsInitAtPos` pour la case (`px`, `py`) : une porte dont la zone la contient (ou
    /// forcée ouverte) s'ouvre, les autres gardent leur état ; puis chacune est posée d'un coup.
    pub(super) fn doors_init_at(&mut self, px: i32, py: i32) {
        for n in 0..self.doors.len() {
            let d = self.doors[n];
            let (cx, cy) = self.door_cell(&d);
            let (zx, zy) = (d.zone[0] + cx, d.zone[1] + cy);
            let inside = zx < px && px < zx + d.zone[2] && zy <= py && py < zy + d.zone[3];
            if (!d.forced && inside) || (d.forced && d.open) {
                self.doors[n].triggered = true;
            }
            let triggered = self.doors[n].triggered;
            if let Some(cell) = self.cells.get_mut(d.cell) {
                let last = cell.last();
                let p = &mut cell.player;
                if triggered {
                    p.forced_mode = 0;
                    p.page = last;
                } else {
                    p.page = cell.sequence.loop_start as i32;
                }
                p.time = 0;
                p.active = false;
            }
            self.door_set_collision(n, triggered);
        }
    }

    /// `DoorForce` (0x15) : la porte n° `n` forcée ouverte (1), forcée fermée (2) ou libre (0).
    pub(super) fn door_force(&mut self, n: usize, mode: u8) -> bool {
        if let Some(d) = self.doors.get_mut(n) {
            match mode {
                1 => d.open = true,
                2 => d.open = false,
                _ => {}
            }
            d.forced = matches!(mode, 1 | 2);
        }
        self.advance_vm();
        true
    }

    /// `AdvScriptCmdMapCellObjSet` (0x1F) : le mot de commande de la cellule `cell`
    /// (`0x02144FC8`) d'après le genre (0 et 4 : une fois, jusqu'à la cible s'il y en a une ;
    /// 1 et 5 : aller-retour jusqu'à la cible, la page de saut absente ; 2 : arrêt ; 3 : en
    /// boucle, jusqu'à la cible s'il y en a une) ; 4 et 5 font attendre le script (état 0x22).
    pub(super) fn cell_obj_set(&mut self, cell: usize, kind: u8, page: i32, target: i32) -> bool {
        let wait = matches!(kind, 4 | 5);
        let (state, mode) = match kind {
            0 | 4 => (if target == -1 { 1 } else { 2 }, 1),
            1 | 5 if page == -1 => (2, 3),
            2 => (1, 0),
            3 => (if target == -1 { 1 } else { 2 }, 2),
            // (Les genres 1 et 5 avec une page de saut laisseraient au jeu des valeurs de
            // registres non posées. Sans effet : aucun script ne les emploie ainsi, test
            // `content::every_script_command_form_is_one_we_play`.)
            _ => (0, 0),
        };
        if let Some(c) = self.cells.get_mut(cell) {
            c.control = (state & 3)
                | ((mode & 7) << 2)
                | ((page as u32 & 0xFF) << 5)
                | ((target as u32 & 0xFF) << 13)
                | 0x20_0000
                | (u32::from(wait) << 22);
        }
        self.advance_vm();
        if wait {
            self.state = 0x22;
        }
        !wait
    }

    /// `MapCellObjStatesRestore`, au retour sur la carte : chaque cellule rechargée est à sa
    /// première page ; le dernier ordre d'un script lui est réappliqué (un aller simple jusqu'à sa
    /// page cible : posée tout de suite sur cette page ; un aller-retour : rien) `[CRA][code lu]`.
    pub(super) fn cells_restore(&mut self) {
        for c in &mut self.cells {
            let word = c.control;
            if word & 3 == 0 {
                continue;
            }
            c.control = (word | 0x20_0000) & !0x40_0000;
            if word & 3 != 2 {
                continue;
            }
            match (word >> 2) & 7 {
                1 => {
                    let page = match (word >> 13) & 0xFF {
                        0xFF => c.sequence.durations.len() as u32 & 0xFF,
                        target => target,
                    };
                    c.control = (c.control & !0x1FFF) | (page << 5) | 1;
                }
                3 => c.control &= !0x20_0000,
                _ => {}
            }
        }
    }

    /// `MapCellObjsAnimStep` (le dessin du tour, avant l'envoi des tuiles) : un saut demandé
    /// (la page, le mode : 0 arrêt, sinon allumée dans ce mode) ; une cellule qui joue jusqu'à
    /// sa cible s'y arrête (en boucle, elle revient à la page de saut). Rend faux quand une
    /// attente du script vient de finir (le directeur repasse alors à l'état 0xC).
    pub(super) fn cells_control_step(&mut self) -> bool {
        let mut going = true;
        for c in &mut self.cells {
            let word = c.control;
            let mode = (word >> 2) & 7;
            let page = ((word >> 5) & 0xFF) as i32;
            let target = ((word >> 13) & 0xFF) as i32;
            if word & 0x20_0000 != 0 {
                c.jump(page);
                c.player.forced_mode = if mode == 0 { 0 } else { mode as u8 };
                c.player.active = mode != 0;
                c.control &= !0x20_0000;
            }
            if c.control & 3 == 2 {
                let cur = c.player.page;
                let duration = i32::from(
                    c.sequence
                        .durations
                        .get(cur.max(0) as usize)
                        .copied()
                        .unwrap_or(0),
                );
                if (cur == target && duration <= (c.player.time >> 12) + 2) || target < cur {
                    if mode == 2 {
                        c.jump(page);
                    } else {
                        c.jump(target);
                        c.player.time = (duration - 2) << 12;
                        c.player.active = false;
                    }
                }
            }
            if c.control & 0x40_0000 != 0 && !c.player.active {
                c.control &= !0x40_0000;
                going = false;
            }
        }
        going
    }

    /// `MapCellObjsAnimAdvance`, chaque cellule de la carte, d'un pas (vitesse 2,0) : le son de la page de chaque cellule (`AnimCellFrameSePlay` :
    /// allumée, à la première image de sa page ; le mode imposé sous 3, l'octet 0 de l'attribut ;
    /// le mode 3 à l'envers, l'octet 1), puis l'avance `[CRA][code lu ; CONFIRMÉ EXP-073 :
    /// relevé du son du jour 1]`.
    pub(super) fn cells_step(&mut self) {
        for MapCell {
            sequence,
            player,
            sounds,
            ..
        } in &mut self.cells
        {
            let attribute = usize::try_from(player.page)
                .ok()
                .and_then(|p| sounds.get(p))
                .copied()
                .unwrap_or(0);
            let k = match player.forced_mode {
                m if m < 3 => attribute & 0xFF,
                3 if player.reverse => (attribute >> 8) & 0xFF,
                _ => 0,
            };
            if player.active
                && player.time == 0
                && let Some(&n) = PAGE_SOUNDS.get(k as usize)
                && n >= 0
            {
                self.sounds
                    .push(crate::sound::SoundRequest::Screen(n as u8));
            }
            player.tick(sequence, 0x1000);
        }
    }
}
