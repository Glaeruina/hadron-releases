//! Les effets de fond d'un écran (`g_bgEffect`, 4 plans de `0x38` octets par écran ; EXP-067,
//! Garage, G4 partie c).
//!
//! Image : un rideau par plan de fond. On le fait glisser (un défilement) ou on le fait
//! grandir et rapetisser (un zoom) ; il avance d'autant d'images qu'en a duré le tour ; arrivé
//! au bout, il montre un état de fin pendant un seul tour, que les écrans guettent pour passer
//! à la suite, puis il s'éteint.
//!
//! En vrai `[CRA][code lu]` : `BgEffectOpen` (`0x0203B9E4`, les zooms), `BgEffectStartScroll`
//! (`0x0203B810`, les défilements), `BgEffectStep` (`0x0203B03C`, un pas par image au plus ;
//! `BgEffectStepBoth(−1)` avance de `FramesSinceLastTick`), `BgEffectGetState` (`0x0203AFE4` :
//! l'état du premier plan du masque). Ici, seule la logique (états et compteurs) ; les
//! matrices et les défilements calculés sont pour le dessin.

/// Les états (`+4`) : 0 éteint ; 2, 3 défilement ; 5, 6 défilement fini ; 7 zoom qui se ferme,
/// 8 qui s'ouvre, 9 fermé qui va se rouvrir ; 10 fermé, 11 ouvert.
pub mod state {
    pub const OFF: u8 = 0;
    pub const SCROLL: u8 = 2;
    pub const SCROLLED: u8 = 5;
    pub const CLOSE: u8 = 7;
    pub const OPEN: u8 = 8;
    pub const CLOSED: u8 = 10;
    pub const OPENED: u8 = 11;
}

/// Un plan (`0x38` octets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Plane {
    /// `+0` : en cours.
    pub active: bool,
    /// `+4`.
    pub state: u8,
    /// `+8` : le compteur, en images.
    pub counter: i32,
    /// `+0xC` : la durée.
    pub length: i32,
    /// `+0x10` : 2, l'effet recommence (va-et-vient) ; 1 sinon.
    pub again: bool,
    /// Un défilement : ses positions de départ et d'arrivée (pixels, la verticale seule ici).
    pub from: i32,
    pub to: i32,
}

/// Les quatre plans d'un écran, et ce que les zooms ont laissé à chaque plan : sa couche
/// montrée ou cachée (bit du plan dans `DISPCNT`, posé à chaque pas d'un zoom : cachée quand
/// son compteur est nul) et son dernier compteur (la matrice affine reste) ; le dernier
/// défilement (la place reste).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BgEffects {
    pub planes: [Plane; 4],
    pub shown: [Option<bool>; 4],
    pub zoom: [Option<(i32, i32)>; 4],
    pub scrolled: [Option<i32>; 4],
}

impl BgEffects {
    /// `BgEffectOpen(écran, état, durée, masque, va-et-vient)` : un zoom (7 se ferme depuis la
    /// durée, 8 s'ouvre depuis 0) sur chaque plan du masque.
    pub fn open(&mut self, st: u8, length: i32, mask: u32) {
        for (k, plane) in self.planes.iter_mut().enumerate() {
            if mask & (1 << k) != 0 {
                *plane = Plane {
                    active: true,
                    state: st,
                    counter: if st == state::CLOSE { length } else { 0 },
                    length,
                    again: false,
                    from: 0,
                    to: 0,
                };
            }
        }
    }

    /// `BgEffectStartScroll(écran, 2, durée, …)` : un défilement sur chaque plan du masque, de
    /// la place `from` à `to` (le décalage vertical du plan, en pixels).
    pub fn scroll(&mut self, length: i32, mask: u32, (from, to): (i32, i32)) {
        for (k, plane) in self.planes.iter_mut().enumerate() {
            if mask & (1 << k) != 0 {
                *plane = Plane {
                    active: true,
                    state: state::SCROLL,
                    counter: 0,
                    length,
                    again: false,
                    from,
                    to,
                };
            }
        }
    }

    /// Les registres de l'écran refaits (`GarageSubScreenSetup` : plans montrés, matrices
    /// identité, places) : ce que les effets y avaient laissé est oublié.
    pub fn forget_registers(&mut self) {
        self.shown = [None; 4];
        self.zoom = [None; 4];
        self.scrolled = [None; 4];
    }

    /// `BgEffectStep(frames, écran)` : un état de fin s'éteint ; un défilement avance et finit
    /// quand il **dépasse** sa durée ; un zoom qui s'ouvre finit quand il l'**atteint**, un zoom
    /// qui se ferme quand il passe sous 1.
    pub fn step(&mut self, frames: i32) {
        for (k, plane) in self.planes.iter_mut().enumerate().filter(|(_, p)| p.active) {
            if matches!(plane.state, 5 | 6 | 10 | 11) {
                *plane = Plane::default();
                continue;
            }
            match plane.state {
                state::CLOSE => {
                    plane.counter -= frames;
                    if plane.counter < 1 {
                        plane.counter = 0;
                        plane.state = if plane.again { 9 } else { state::CLOSED };
                    }
                }
                state::OPEN => {
                    plane.counter += frames;
                    if plane.length <= plane.counter {
                        plane.counter = plane.length;
                        plane.state = state::OPENED;
                    }
                }
                9 if plane.again => {
                    plane.counter = 0;
                    plane.state = state::OPEN;
                }
                2 | 3 => {
                    plane.counter += frames;
                    if plane.length < plane.counter {
                        plane.counter = plane.length;
                        plane.state = match (plane.state, plane.again) {
                            (2, true) => 4,
                            (2, false) => state::SCROLLED,
                            _ => 6,
                        };
                    }
                }
                4 if plane.again => {
                    plane.counter = 0;
                    plane.state = 3;
                }
                _ => {}
            }
            // Ce que le pas laisse au dessin : un zoom montre ou cache sa couche et garde son
            // compteur ; un défilement, sa place (`VEC_Lerp2D` au poids `EaseSine`).
            match plane.state {
                7..=11 => {
                    self.shown[k] = Some(plane.counter != 0);
                    self.zoom[k] = Some((plane.counter, plane.length));
                }
                2..=6 => {
                    let w = crate::ending::ease(plane.counter, plane.length);
                    let y = ((i64::from(plane.from) * i64::from(0x1000 - w)
                        + i64::from(plane.to) * i64::from(w))
                        >> 12) as i32;
                    self.scrolled[k] = Some(y);
                }
                _ => {}
            }
        }
    }

    /// `BgEffectGetState(écran, masque)` : l'état du premier plan du masque (0 si vide).
    pub fn state(&self, mask: u32) -> u8 {
        (0..4)
            .find(|k| mask & (1 << k) != 0)
            .map_or(0, |k| self.planes[k].state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zoom_opens_in_five_tours_of_two_frames_and_ends_shown_once() {
        let mut e = BgEffects::default();
        e.open(state::OPEN, 10, 4);
        let seen: Vec<u8> = (0..7)
            .map(|_| {
                e.step(2);
                e.state(4)
            })
            .collect();
        assert_eq!(seen, [8, 8, 8, 8, 11, 0, 0]);
    }

    #[test]
    fn a_scroll_ends_after_passing_its_length() {
        let mut e = BgEffects::default();
        e.scroll(10, 2, (32, 0));
        let seen: Vec<u8> = (0..7)
            .map(|_| {
                e.step(2);
                e.state(2)
            })
            .collect();
        // 2, 4, 6, 8, 10 (pas encore au-delà), 12 : fini au 6e tour.
        assert_eq!(seen, [2, 2, 2, 2, 2, 5, 0]);
    }
}
