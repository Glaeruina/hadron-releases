//! Le temps de l'animation d'un portrait de l'aventure (12.4 c2, EXP-073) : la multicellule du
//! NMAR et les animations de cellules de ses nœuds (`AdvMultiCellAnimStartSeq`,
//! `NNS_G2dTickMCAnimation`, `MultiCellInstanceSetData` du genre 1), réduites à ce que la
//! logique lit : `AdvMultiCellAnimsDone` tient l'animation pour finie quand aucun nœud de la
//! multicellule montrée n'affiche une cellule d'**un seul** sprite `[CRA][code lu]`.
//!
//! Image : le petit théâtre du portrait (voir `hadron_client::portrait`, qui le dessine), dont on
//! ne garde ici que l'horloge : quel décor est monté, et quelle page chaque acteur montre.

use std::sync::Arc;

use crate::cell_anim::{CellPlayer, CellSequence};

/// Une séquence (NMAR ou NANR) : son temps (durées, mode, reprise) et l'élément de chaque page
/// (la multicellule pour le NMAR, la cellule pour le NANR).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortraitSequence {
    pub timing: CellSequence,
    pub elements: Vec<u16>,
}

/// Un nœud d'une multicellule : son n° d'animation (`cell_animation`), sa séquence du NANR, son
/// mode (1 : avancé au temps écoulé quand la multicellule est posée).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortraitNode {
    pub anim: u8,
    pub sequence: u16,
    pub play_mode: u8,
}

/// Une multicellule : le nombre de ses animations et ses nœuds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortraitMulti {
    pub anims: u16,
    pub nodes: Vec<PortraitNode>,
}

/// Ce que la logique lit d'une archive `portrait/<nom>.lz`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortraitData {
    pub nmar: Vec<PortraitSequence>,
    pub multis: Vec<PortraitMulti>,
    pub nanr: Vec<PortraitSequence>,
    /// Pour chaque cellule du NCER : un seul sprite.
    pub single: Vec<bool>,
}

/// Une animation de portrait en cours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortraitAnim {
    data: Arc<PortraitData>,
    sequence: usize,
    mc: CellPlayer,
    /// Le temps écoulé au début de la page ouverte du NMAR (images, 16 bits).
    elapsed: u16,
    multi: usize,
    /// Une animation de cellules par n° : sa séquence du NANR et son lecteur.
    cells: Vec<(usize, CellPlayer)>,
}

impl PortraitAnim {
    /// `AdvMultiCellAnimStartSeq(sequence)` : la séquence du NMAR posée (temps écoulé 0, sa
    /// première multicellule et ses nœuds posés), vitesse 1,0.
    pub fn start(data: Arc<PortraitData>, sequence: usize) -> Self {
        let count = data
            .multis
            .iter()
            .map(|m| usize::from(m.anims))
            .max()
            .unwrap_or(0);
        let mut cell = CellPlayer::started(0x1000);
        cell.active = false;
        let mut a = Self {
            sequence,
            mc: CellPlayer::started(0x1000),
            elapsed: 0,
            multi: 0,
            cells: vec![(0, cell); count],
            data,
        };
        a.multi = a.nmar_element();
        a.set_data(0);
        a
    }

    /// La même animation reprise sur une autre séquence du NMAR (`AdvMultiCellAnimStartSeq`).
    pub fn restarted(&self, sequence: usize) -> Self {
        Self::start(Arc::clone(&self.data), sequence)
    }

    fn nmar(&self) -> Option<&PortraitSequence> {
        self.data.nmar.get(self.sequence)
    }

    /// La multicellule de la page ouverte du NMAR.
    fn nmar_element(&self) -> usize {
        self.nmar()
            .and_then(|s| s.elements.get(self.mc.page as usize))
            .map_or(0, |&e| usize::from(e))
    }

    /// `MultiCellInstanceSetData` (genre 1) : chaque n° d'animation prend la séquence du premier
    /// nœud qui le porte, allumée ; en mode 1, avancée d'emblée de `time` images (modulo sa
    /// durée si elle boucle, sinon au plus sa durée).
    fn set_data(&mut self, time: u16) {
        let Some(mc) = self.data.multis.get(self.multi).cloned() else {
            return;
        };
        let mut set = vec![false; usize::from(mc.anims)];
        for node in &mc.nodes {
            let k = usize::from(node.anim);
            if set.get(k).copied().unwrap_or(true) || k >= self.cells.len() {
                continue;
            }
            let Some(seq) = self.data.nanr.get(usize::from(node.sequence)) else {
                continue;
            };
            let speed = self.cells[k].1.speed;
            let mut player = CellPlayer::started(speed);
            if node.play_mode == 1 {
                let length: u32 = seq.timing.durations.iter().map(|&d| u32::from(d)).sum();
                let looping = matches!(seq.timing.mode, 2 | 4);
                let t = u32::from(time);
                let by = if looping {
                    t.checked_rem(length).unwrap_or(0)
                } else {
                    t.min(length)
                };
                player.tick(&seq.timing, (by << 12) as i32);
            }
            self.cells[k] = (usize::from(node.sequence), player);
            set[k] = true;
        }
    }

    /// `AdvPortraitAnimStep` : deux fois `NNS_G2dTickMCAnimation(1,0)` ; une page du NMAR qui
    /// tourne pose sa multicellule (ses nœuds au temps écoulé), sinon les animations de la
    /// multicellule montrée avancent de 1,0.
    /// Pour le dessin : la multicellule montrée, et la séquence du NANR et la page de chaque
    /// animation de cellules (par n° d'animation).
    pub fn shown(&self) -> (usize, Vec<(usize, usize)>) {
        let pages = self
            .cells
            .iter()
            .map(|(seq, p)| (*seq, usize::try_from(p.page).unwrap_or(0)))
            .collect();
        (self.multi, pages)
    }

    pub fn tick(&mut self) {
        for _ in 0..2 {
            let Some(seq) = self.nmar().cloned() else {
                return;
            };
            let duration = seq
                .timing
                .durations
                .get(self.mc.page as usize)
                .copied()
                .unwrap_or(0);
            if self.mc.tick(&seq.timing, 0x1000) {
                self.elapsed = self.elapsed.wrapping_add(duration);
                self.multi = self.nmar_element();
                self.set_data(self.elapsed);
            } else {
                let count = self
                    .data
                    .multis
                    .get(self.multi)
                    .map_or(0, |m| usize::from(m.anims));
                let data = Arc::clone(&self.data);
                for (s, player) in self.cells.iter_mut().take(count) {
                    if let Some(seq) = data.nanr.get(*s) {
                        player.tick(&seq.timing, 0x1000);
                    }
                }
            }
        }
    }

    /// `AdvMultiCellAnimsDone` : aucun nœud de la multicellule montrée sur une cellule d'un seul
    /// sprite.
    pub fn done(&self) -> bool {
        let Some(mc) = self.data.multis.get(self.multi) else {
            return true;
        };
        !mc.nodes.iter().any(|node| {
            self.cells
                .get(usize::from(node.anim))
                .and_then(|(s, player)| self.data.nanr.get(*s)?.elements.get(player.page as usize))
                .is_some_and(|&cell| self.data.single.get(usize::from(cell)) == Some(&true))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(durations: &[u16], elements: &[u16], mode: u8) -> PortraitSequence {
        PortraitSequence {
            timing: CellSequence {
                durations: durations.to_vec(),
                mode,
                loop_start: 0,
            },
            elements: elements.to_vec(),
        }
    }

    #[test]
    fn done_when_no_node_shows_a_single_sprite_cell() {
        // Une multicellule, un nœud qui joue : 4 images sur la cellule 0 (un seul sprite), puis
        // la cellule 1 (deux sprites), en boucle.
        let data = Arc::new(PortraitData {
            nmar: vec![seq(&[100], &[0], 2)],
            multis: vec![PortraitMulti {
                anims: 1,
                nodes: vec![PortraitNode {
                    anim: 0,
                    sequence: 0,
                    play_mode: 1,
                }],
            }],
            nanr: vec![seq(&[4, 4], &[0, 1], 2)],
            single: vec![true, false],
        });
        let mut a = PortraitAnim::start(data, 0);
        assert!(!a.done());
        // Deux tours (deux pas de 1,0 chacun) : la cellule 1.
        a.tick();
        a.tick();
        assert!(a.done());
    }
}
