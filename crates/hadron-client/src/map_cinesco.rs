//! Les bandes de cinémascope de la carte (`AdvCinesco`, `scenario/cinesco.lz`, EXP-073, d3).
//!
//! Image : deux bandes noires, une en haut, une en bas de l'écran de la carte, toujours
//! dessinées (hors de l'écran au repos) ; pendant une scène, elles glissent de 12 pixels vers
//! l'intérieur. La commande `CinescoBars` (dans la simulation : le compteur
//! `scene.bars_anim`) pose leurs animations à une page et les arrête, puis les fait jouer :
//! - entrée (16 tours) : page 0 au compteur 0, lecture vers l'avant au compteur 10 ;
//! - sortie (12 tours) : page 5 et lecture à l'envers au compteur 0 ;
//! - au bout, arrêt ; l'écran du haut au noir, ou déjà dans l'état voulu : la page d'arrivée
//!   tout de suite.
//!
//! Le directeur les dessine à chaque tour de carte où la roue du menu n'est pas montrée
//! (`AdvCinescoDraw` : cases 77 à 96 de l'OAM du haut, la multicellule en (128, 96), au
//! caractère `0x3A9` de plus), puis avance leurs animations de 1,0 après la fin d'image
//! (`AdvCinescoAnimStep`) `[CRA][code lu ; CONFIRMÉ EXP-073]` (l'OAM relevée à l'image 3 401).

use hadron_assets::CinescoArt;
use hadron_formats::FrameElement;

use crate::hud2d::Oam;

/// La place de la multicellule (pixels) et ses deux nœuds : (y du nœud, séquence du NANR).
const PLACE: (i32, i32) = (128, 96);
const NODES: [(i32, usize); 2] = [(-96, 1), (96, 0)];
/// Le premier caractère des bandes dans la mémoire des sprites (`0x1D480` / 128).
pub const FIRST_CHAR: u16 = 0x3A9;
/// La place des tuiles dans la mémoire des sprites du haut.
pub const TILES_AT: usize = 0x1D480;
/// La dernière page des deux séquences (±12 pixels).
const LAST_PAGE: usize = 5;

/// Les deux animations des bandes, jouées ensemble (mêmes durées).
#[derive(Clone, Debug)]
pub struct CinescoBars {
    art: CinescoArt,
    page: usize,
    /// Le temps passé sur la page (fx32).
    time: i32,
    /// La lecture en cours : `Some(true)` vers l'avant, `Some(false)` à l'envers.
    play: Option<bool>,
    /// Le sens de la commande en cours (vrai : l'entrée).
    entering: bool,
}

impl CinescoBars {
    /// Les bandes chargées (`AdvCinescoLoad`) : page 0, arrêtées.
    pub fn new(art: CinescoArt) -> Self {
        Self {
            art,
            page: 0,
            time: 0,
            play: None,
            entering: false,
        }
    }

    /// Les tuiles des bandes dans la mémoire des sprites du haut.
    pub fn place(&self, obj: &mut [u8]) {
        let end = (TILES_AT + self.art.tiles.len()).min(obj.len());
        obj[TILES_AT..end].copy_from_slice(&self.art.tiles[..end - TILES_AT]);
    }

    fn duration(&self) -> i32 {
        self.art.sequences[NODES[0].1]
            .frames
            .get(self.page)
            .map_or(1, |f| i32::from(f.duration))
            << 12
    }

    /// Rechargées (`AdvCinescoLoad`, au retour d'un écran ou d'un film : `AdvDirectorInit`) :
    /// page 0, arrêtées, hors de l'écran.
    pub fn reload(&mut self) {
        self.jump(0);
        self.entering = false;
    }

    fn jump(&mut self, page: usize) {
        self.page = page;
        self.time = 0;
        self.play = None;
    }

    /// Ce que la commande a fait pendant le tour : l'état des bandes de la simulation avant et
    /// après (montrées, compteur).
    pub fn follow(&mut self, before: (bool, Option<i32>), after: (bool, Option<i32>)) {
        match (before.1, after.1) {
            // L'animation finie, ou posée d'un coup (déjà dans l'état voulu, l'écran du haut
            // au noir) : la page d'arrivée, arrêtée.
            (_, None) => {
                if before.1.is_some() || before.0 != after.0 {
                    self.jump(if after.0 { LAST_PAGE } else { 0 });
                }
            }
            // Le compteur `c` passé à ce tour.
            (Some(c), Some(_)) => {
                if c == 0 {
                    self.entering = !before.0;
                    if self.entering {
                        self.jump(0);
                    } else {
                        self.jump(LAST_PAGE);
                        self.play = Some(false);
                        // À l'envers, la page de départ dure un pas de plus (un pas sans effet) :
                        // la règle mesurée `[CRA][hypothèse vérifiée EXP-073]` (les sorties des
                        // bandes du jour 1, empreintes ; le mécanisme de `NNS_G2dTickMCAnimation`
                        // en lecture inverse n'est pas lu).
                        self.time = -0x1000;
                    }
                } else if self.entering && c == 10 {
                    self.play = Some(true);
                }
            }
            // La mise en route (le compteur posé à 0) : rien encore.
            (None, Some(_)) => {}
        }
    }

    /// `AdvCinescoDraw` : les sprites des deux nœuds dans les cases 77 à 96 de `oam`.
    pub fn draw(&self, oam: &mut Oam, first: usize, count: usize) {
        oam.begin(first, count);
        for &(node_y, sequence) in &NODES {
            let Some(frame) = self
                .art
                .sequences
                .get(sequence)
                .and_then(|s| s.frames.get(self.page))
            else {
                continue;
            };
            let (cell, dx, dy) = match frame.element {
                FrameElement::Translation { cell, x, y } => (cell, i32::from(x), i32::from(y)),
                other => (other.cell(), 0, 0),
            };
            if let Some(c) = self.art.cells.cells.get(usize::from(cell)) {
                oam.draw_cell(c, PLACE.0 + dx, PLACE.1 + node_y + dy);
            }
        }
        let end = oam.next_free();
        for entry in &mut oam.entries[first..end] {
            entry[2] = (entry[2] & !0x3FF) | ((entry[2] & 0x3FF) + FIRST_CHAR) & 0x3FF;
        }
        oam.finish();
    }

    /// `AdvCinescoAnimStep` : 1,0 de plus, en avant ou à l'envers, jusqu'au bout de la séquence.
    pub fn tick(&mut self) {
        let Some(forward) = self.play else {
            return;
        };
        self.time += 0x1000;
        while self.time >= self.duration() {
            self.time -= self.duration();
            match (forward, self.page) {
                (true, p) if p < LAST_PAGE => self.page += 1,
                (false, p) if p > 0 => self.page -= 1,
                _ => {
                    self.time = 0;
                    break;
                }
            }
        }
    }
}
