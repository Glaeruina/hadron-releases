//! Le portrait de l'aventure (`AdvPortrait*`, overlay 3) : une animation de multicellule jouée
//! et dessinée comme le jeu (EXP-067, Notes, partie d2c3). Écrit une fois pour Notes et les
//! dialogues de la carte (11.4).
//!
//! Image : un petit théâtre. Le NMAR dit quel décor (quelle multicellule) monter, et pour
//! combien de temps ; chaque décor place 2 ou 3 acteurs (les nœuds), et chaque acteur joue son
//! propre dessin animé (une séquence du NANR : la tête qui cligne, la bouche…). À chaque
//! changement de décor, les acteurs reprennent leur rôle là où le temps écoulé les mène.
//!
//! Le jeu crée l'instance du « genre 1 » (`AdvMultiCellAnimStartSeq` : une animation de
//! cellules par n° d'animation, partagée par les nœuds de même n°) `[CRA][code lu]`.

use hadron_assets::PortraitArt;
use hadron_formats::{MultiCell, PlayMode, Sequence};

use crate::cell_anim::CellAnimation;
use crate::hud2d::Oam;

/// Les sprites d'un portrait au plus (`AdvPortraitDraw` : 16 OBJ).
pub const MAX_OBJS: usize = 16;

/// Un portrait allumé.
#[derive(Clone, Debug)]
pub struct Portrait {
    pub art: PortraitArt,
    /// Le lecteur du NMAR : sa « cellule » est le n° de la multicellule montrée.
    mc: CellAnimation,
    /// Le temps écoulé, en images, au début de la page ouverte du NMAR (16 bits, la somme des
    /// durées des pages passées).
    elapsed: u16,
    /// La multicellule montrée.
    multi_cell: usize,
    /// Une animation de cellules par n° d'animation (`MultiCellBankMaxCellAnims`).
    cell_anims: Vec<CellAnimation>,
    /// Sa place (`AdvPortraitSetPos` : `+0x28`, `+0x2C`, en pixels).
    pub x: i32,
    pub y: i32,
    /// Semi-transparent (`+4`) et priorité 2 (`+8`) : les apparitions des dialogues.
    pub semi_transparent: bool,
    pub priority_2: bool,
}

/// Le temps total d'une séquence, en images.
fn total(sequence: &Sequence) -> u32 {
    sequence.frames.iter().map(|f| u32::from(f.duration)).sum()
}

impl Portrait {
    /// `AdvPortraitLoad` puis `AdvMultiCellAnimStartSeq(sequence)` : la séquence du NMAR posée
    /// (`NNS_G2dSetAnimSequenceToMCAnimation` : temps écoulé 0, sa première multicellule et ses
    /// nœuds posés), vitesse 1,0, au centre (0x80, 0x60).
    pub fn load(art: &PortraitArt, sequence: usize) -> Self {
        let empty = Sequence {
            kind: 0,
            element: hadron_formats::ElementKind::Index,
            play_mode: PlayMode::Forward,
            loop_start: 0,
            frames: Vec::new(),
        };
        let seq = art.multi_sequences.get(sequence).unwrap_or(&empty);
        let mut mc = CellAnimation::new(seq);
        mc.start(0x1000);
        // Les animations de cellules, sur la séquence 0 du NANR au départ (genre 1).
        let count = art
            .multi_cells
            .multi_cells
            .iter()
            .map(|m| usize::from(m.cell_animation_count))
            .max()
            .unwrap_or(0);
        let first = art.sequences.first().unwrap_or(&empty);
        let cell_anims = vec![CellAnimation::new(first); count];
        let mut p = Self {
            art: art.clone(),
            multi_cell: usize::from(mc.placement.cell),
            mc,
            elapsed: 0,
            cell_anims,
            x: 0x80,
            y: 0x60,
            semi_transparent: false,
            priority_2: false,
        };
        p.set_data(0);
        p
    }

    /// La multicellule montrée.
    fn shown(&self) -> Option<&MultiCell> {
        self.art.multi_cells.multi_cells.get(self.multi_cell)
    }

    /// `MultiCellInstanceSetData` (genre 1) : chaque n° d'animation prend la séquence du
    /// premier nœud qui le porte, allumée ; en mode 1, elle est avancée d'emblée de `time`
    /// images (modulo sa durée si elle boucle, sinon au plus sa durée).
    fn set_data(&mut self, time: u16) {
        let Some(mc) = self.shown().cloned() else {
            return;
        };
        // Les drapeaux « déjà posée » (`+0x54`) remis à zéro pour les animations de celle-ci.
        let mut set = vec![false; usize::from(mc.cell_animation_count)];
        for node in &mc.nodes {
            let k = usize::from(node.cell_animation());
            if set.get(k).copied().unwrap_or(true) || k >= self.cell_anims.len() {
                continue;
            }
            let Some(sequence) = self.art.sequences.get(usize::from(node.sequence)) else {
                continue;
            };
            // `NNS_G2dSetCellAnimationSequence` : page 0, temps 0, la vitesse gardée.
            let speed = self.cell_anims[k].speed;
            let mut anim = CellAnimation::new(sequence);
            anim.start(speed);
            if node.play_mode() == 1 {
                let length = total(sequence);
                let looping = matches!(
                    sequence.play_mode,
                    PlayMode::ForwardLoop | PlayMode::PingPongLoop
                );
                let t = u32::from(time);
                let by = if looping {
                    t.checked_rem(length).unwrap_or(0)
                } else {
                    t.min(length)
                };
                anim.step((by << 12) as i32);
            }
            self.cell_anims[k] = anim;
            set[k] = true;
        }
    }

    /// `AdvPortraitAnimStep` : deux fois `NNS_G2dTickMCAnimation(1,0)`. À chaque fois : si la
    /// page du NMAR tourne, le temps écoulé gagne la durée de la page quittée, la multicellule
    /// de la nouvelle page est posée (ses nœuds avancés au temps écoulé) ; sinon les animations
    /// de la multicellule montrée avancent de 1,0.
    pub fn tick(&mut self) {
        for _ in 0..2 {
            let duration = self
                .mc
                .sequence()
                .frames
                .get(self.mc.frame)
                .map_or(0, |f| f.duration);
            if self.mc.step(0x1000) {
                self.elapsed = self.elapsed.wrapping_add(duration);
                self.multi_cell = usize::from(self.mc.placement.cell);
                self.set_data(self.elapsed);
            } else {
                let count = self
                    .shown()
                    .map_or(0, |m| usize::from(m.cell_animation_count));
                for anim in self.cell_anims.iter_mut().take(count) {
                    anim.step(0x1000);
                }
            }
        }
    }

    /// `AdvPortraitDraw` dans la part ouverte de `oam` : nœud par nœud
    /// (`NNS_G2dMakeSimpleMultiCellToOams`, `MultiCellNodeToOams`), la cellule montrée par son
    /// animation, à la place du portrait + celle du nœud + celle de la page (16 bits), au plus
    /// [`MAX_OBJS`] sprites ; puis semi-transparence, priorité 2 et mosaïque au besoin.
    pub fn draw(&self, oam: &mut Oam, mosaic: bool) {
        let Some(mc) = self.shown() else {
            return;
        };
        let first = oam.next_free();
        for node in &mc.nodes {
            let Some(anim) = self.cell_anims.get(usize::from(node.cell_animation())) else {
                continue;
            };
            let Some(cell) = self.art.cells.cells.get(usize::from(anim.placement.cell)) else {
                continue;
            };
            let x = i32::from(anim.placement.x.wrapping_add(node.x));
            let y = i32::from(anim.placement.y.wrapping_add(node.y));
            oam.draw_cell(cell, self.x + x, self.y + y);
        }
        let end = oam.next_free();
        for entry in &mut oam.entries[first..end] {
            if self.semi_transparent {
                entry[0] = (entry[0] & !0x0C00) | 0x0400;
            }
            if self.priority_2 {
                entry[2] = (entry[2] & !0x0C00) | 0x0800;
            }
            entry[0] = (entry[0] & !0x1000) | (u16::from(mosaic) << 12);
        }
    }
}
