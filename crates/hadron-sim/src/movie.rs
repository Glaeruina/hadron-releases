//! Le lecteur de films (`MoviePlayerRun`) et les logos du démarrage (`CompanyLogosRun`),
//! EXP-068, partie g4. Le décodage des images est ailleurs (`hadron_formats::VxDecoder`) : ici,
//! seulement **quand** avancer, les sons et les luminosités.
//!
//! Image : un projectionniste. À chaque tour, il regarde son carnet (« à l'image 10, le bruit
//! de flamme »), vérifie qu'on ne lui demande pas d'arrêter, avance la pellicule d'une image,
//! et tourne le bouton de la lampe d'un cran ; à la fin, il fond l'écran au blanc ou au noir.
//!
//! Fiche : `docs/re/systems/movie-player.md`.

/// `BrightnessStepTowardA` / `B` : si `level` est **déjà** à `target`, rend vrai ; sinon,
/// quand `counter % period == 0`, s'en rapproche de `step` (borné à la cible), et rend faux.
pub fn brightness_step(level: &mut i8, counter: u32, target: i8, period: u32, step: i8) -> bool {
    if *level == target {
        return true;
    }
    if counter.is_multiple_of(period) {
        *level = if target < *level {
            (*level - step).max(target)
        } else {
            (*level + step).min(target)
        };
    }
    false
}

/// L'image de l'écran du haut des logos (en bas : l'avis ESRB, tout du long).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logo {
    Nintendo,
    Noise,
    Actimagine,
}

/// Les logos du démarrage : un tour par image d'écran (`FrameEnd(1)`).
#[derive(Clone, Debug)]
pub struct Logos {
    state: u8,
    /// Le compteur d'images de l'état en cours (remis à 0 à chaque changement).
    counter: u32,
    /// Le niveau commun des deux écrans.
    level: i8,
    /// Les luminosités écrites ce tour (haut, bas), visibles au tour suivant.
    pending: [i8; 2],
    logo: Logo,
    done: bool,
}

impl Default for Logos {
    fn default() -> Self {
        Self::new()
    }
}

impl Logos {
    /// Au départ : tout au blanc (+16), Nintendo en haut.
    pub fn new() -> Self {
        Self {
            state: 0,
            counter: 0,
            level: 16,
            pending: [16, 16],
            logo: Logo::Nintendo,
            done: false,
        }
    }

    /// Un tour ; rend vrai quand les logos sont finis (ce tour-là n'affiche plus rien).
    pub fn tour(&mut self) -> bool {
        // Avec un compteur remis à 0, le tour suivant le trouve à 1.
        fn next(s: &mut Logos, state: u8) {
            s.state = state;
            s.counter = 0;
        }
        match self.state {
            // Les deux écrans sortent du blanc, puis rentrent au noir : le pas du bas, le haut
            // recopié.
            0 | 10 => {
                let target = if self.state == 0 { 0 } else { -16 };
                if brightness_step(&mut self.level, self.counter, target, 3, 1) {
                    let state = if self.state == 0 { 1 } else { 100 };
                    next(self, state);
                }
                self.pending = [self.level; 2];
            }
            // Les attentes de 60 images.
            1 | 4 | 7 => {
                if self.counter > 60 {
                    let state = [2, 5, 10][usize::from(self.state / 3)];
                    next(self, state);
                }
            }
            // Le haut au blanc, puis le logo suivant.
            2 | 5 => {
                if brightness_step(&mut self.level, self.counter, 16, 3, 3) {
                    self.logo = if self.state == 2 {
                        Logo::Noise
                    } else {
                        Logo::Actimagine
                    };
                    let state = self.state + 1;
                    next(self, state);
                }
                self.pending[0] = self.level;
            }
            // Le haut revient du blanc.
            3 | 6 => {
                if brightness_step(&mut self.level, self.counter, 0, 3, 3) {
                    let state = self.state + 1;
                    next(self, state);
                }
                self.pending[0] = self.level;
            }
            _ => {
                self.done = true;
                return true;
            }
        }
        self.counter += 1;
        false
    }

    /// Les luminosités (haut, bas) écrites par le dernier tour : visibles à l'image suivante.
    pub fn brightness(&self) -> [i8; 2] {
        self.pending
    }

    /// Le logo de l'écran du haut.
    pub fn logo(&self) -> Logo {
        self.logo
    }
}

/// Le film d'ouverture, qui finit au blanc (`Main`, film 9).
pub const OPENING_FILM: u32 = 9;

/// Les films de l'histoire : l'état du jeu 0xD + n (`PlayMovie n`) joue le film `STORY_FILMS[n]`
/// (`MOV00`(n + 1)), jamais sautable depuis l'histoire `[CRA][code lu : GameFlowLoop]`.
pub const STORY_FILMS: [u32; 6] = [1, 3, 4, 5, 6, 7];

/// Le film de l'histoire de l'état du jeu `state` (0xD à 0x12), sinon `None`.
pub fn story_film(state: i32) -> Option<u32> {
    let n = usize::try_from(state.checked_sub(0xD)?).ok()?;
    STORY_FILMS.get(n).copied()
}

/// Un son demandé par un film : `SoundCuePlay(1, 4, n)` ou l'arrêt de la séquence `n` de
/// l'archive 4 (`NNS_SndPlayerStopSeqBySeqArcIdx(4, n, 0)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovieCue {
    Play(u8),
    /// `SoundCuePlay(10, 4, n)`.
    PlayAll(u8),
    Stop(u8),
}

/// Les sons d'un film, selon le nombre d'images déjà lues (`MoviePlayerStep`) : `Play(n)` est
/// `SoundCuePlay(1, 4, n)`, sauf `PlayAll` (`SoundCuePlay(10, 4, n)`, film 5) `[CRA][code lu]`.
/// Un film arrêté sur une image (un bouton) rejoue le son de cette image à chaque tour.
fn cues(movie: u32, frame_index: u32) -> &'static [MovieCue] {
    use MovieCue::{Play, PlayAll, Stop};
    match (movie, frame_index) {
        (9, 10) => &[Play(30)],
        (9, 20) => &[Play(31)],
        (3, 0) => &[Play(29)],
        (3, 2) => &[Play(4)],
        (3, 26) => &[Play(5)],
        (3, 55) => &[Stop(29), Play(6)],
        (3, 85) => &[Play(12)],
        (3, 105) => &[Play(13)],
        (3, 140) => &[Play(14)],
        (3, 158) => &[Play(15)],
        (3, 180) => &[Play(16)],
        // Le film 1 (le déploiement du Robo).
        (1, 2) => &[Play(0)],
        (1, 10) => &[Play(1)],
        (1, 0x23) => &[Play(2)],
        (1, 0x2D | 0x39 | 0x41 | 0x46) => &[Play(3)],
        (1, 0x5F) => &[Play(0x1D)],
        (1 | 2, 0x61) => &[Play(4)],
        (1 | 2, 0x79) => &[Play(5)],
        (1, 0x96) => &[Stop(0x1D), Play(6)],
        (2, 0x96) => &[Play(6)],
        (1 | 2, 0xB4) => &[Play(7)],
        (1 | 2, 0xD2) => &[Play(8)],
        (1 | 2, 0xE6 | 0xF8) => &[Play(9)],
        (1 | 2, 0x109) => &[Play(10)],
        (5, 0x82) => &[PlayAll(0x16)],
        (5, 0x4B | 0x7D | 0xE1 | 0x113 | 0x96) => &[Play(0x17)],
        (5, 1) => &[PlayAll(0x18)],
        (5, 0x1E | 200 | 0xF0) => &[Play(0x19)],
        (6, 1) => &[Play(0x1C)],
        (6, 0x46) => &[Play(0x1B)],
        (6, 0x96) => &[Play(0x1A)],
        (7, 1) => &[Play(0x14)],
        (7, 0x50) => &[Play(0x12)],
        (7, 0x57) => &[Play(0x11)],
        (7, 100) => &[Play(0x13)],
        (7, 0xA5) => &[Play(0x15)],
        (8, 100) => &[Play(6)],
        (8, 0x23) => &[Play(0xC)],
        (8, 0x37) => &[Play(0xD)],
        (8, 0x5A) => &[Play(0xE)],
        (8, 0x6C) => &[Play(0xF)],
        (8, 0x82) => &[Play(0x10)],
        _ => &[],
    }
}

/// Le geste attendu par un film non sautable à une image (`MoviePlayerStep`) : le bouton montré,
/// puis un toucher à moins de 32 px d'un point, ou un glissé vers la droite (au moins 10 px
/// entre deux relevés) `[CRA][code lu]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gesture {
    Tap(i32, i32),
    Swipe,
}

/// Un bouton attendu : son geste, son n° dans l'incrustation, le décalage de dessin posé avec
/// lui (sinon celui d'avant).
type Button = (Gesture, usize, Option<(i32, i32)>);

/// Le bouton de l'incrustation montré à cette image (`MovieButtonShow`), son geste, et le
/// décalage de dessin posé avec lui (`MovieOverlaySetOffset`, sinon celui d'avant)
/// `[CRA][code lu]`.
fn button(movie: u32, frame_index: u32) -> Option<Button> {
    match (movie, frame_index) {
        (1, 1) => Some((Gesture::Tap(0x82, 0x4D), 0, Some((-2, -33)))),
        (1, 0x60) | (2 | 3, 1) => Some((Gesture::Swipe, 2, None)),
        (1 | 2, 0x78) => Some((Gesture::Tap(0x80, 0x46), 1, Some((0, -26)))),
        (3, 0x19) => Some((Gesture::Tap(0x80, 0x78), 1, Some((0, 24)))),
        _ => None,
    }
}

/// Ce qu'un tour du lecteur demande.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovieTour {
    /// Décoder et afficher l'image suivante des deux écrans (la n° `frame_index − 1`).
    pub advance: bool,
    /// Ce qu'a rendu `MoviePlayerStep` ce tour (1 continue, 0 fini, −1 sauté) ; `None` pendant
    /// le fondu de sortie.
    pub step: Option<i32>,
    pub cues: Vec<MovieCue>,
    /// Le film est fermé : ce qu'a rendu `MoviePlayerRun` (0, ou −1 s'il a été sauté).
    pub done: Option<i32>,
}

/// Un film en cours (`MoviePlayerRun`) : un tour = au moins 4 images d'écran (`FrameEnd(4)`).
#[derive(Clone, Debug)]
pub struct MoviePlayer {
    movie: u32,
    skippable: bool,
    /// Nombre d'images du film du haut (le lecteur s'arrête quand il les a toutes lues).
    frames: u32,
    /// Images déjà lues.
    frame_index: u32,
    level: i8,
    pending: [i8; 2],
    /// `Some(rendu)` : le fondu de sortie est en cours.
    closing: Option<i32>,
    /// Le film avance (`+0x18`) : 0 quand il attend le geste d'un bouton.
    advancing: bool,
    /// Le relevé d'avant du stylet (posé : sa place), pour un toucher neuf et le glissé.
    prev_touch: Option<(i32, i32)>,
    /// Les trois boutons de l'incrustation montrés (`+0xD4`, mot `+8` de chaque animation) et
    /// le décalage de leur dessin (`+0`, `+4`).
    pub buttons: [bool; 3],
    pub offset: (i32, i32),
}

impl MoviePlayer {
    /// Un film qui commence : niveau −16 (noir), un pas du haut (−15) et du bas (−14), puis
    /// la remise à zéro de l'affichage recopie le haut dans les deux registres (−15, −15).
    pub fn new(movie: u32, skippable: u32, frames: u32) -> Self {
        let mut level = -16;
        brightness_step(&mut level, 0, 0, 1, 1);
        let top = level;
        brightness_step(&mut level, 0, 0, 1, 1);
        Self {
            movie,
            skippable: skippable != 0,
            frames,
            frame_index: 0,
            level,
            pending: [top, top],
            closing: None,
            advancing: true,
            prev_touch: None,
            buttons: [false; 3],
            offset: (0, 0),
        }
    }

    /// Un tour. `pressed` : les touches pressées depuis la lecture d'avant (`g_pad + 2`) ;
    /// `touch` : le stylet posé, et sa place sur l'écran du bas.
    pub fn tour(&mut self, pressed: u16, touch: Option<(i32, i32)>) -> MovieTour {
        let mut tour = MovieTour::default();
        // `ReadTouchState` : un toucher neuf (posé à ce relevé, levé au précédent).
        let new_touch = touch.is_some() && self.prev_touch.is_none();
        let prev = self.prev_touch;
        self.prev_touch = touch;
        match self.closing {
            None => {
                // Un film non sautable attend son geste à certaines images.
                if !self.skippable
                    && let Some((g, b, offset)) = button(self.movie, self.frame_index)
                {
                    self.buttons[b] = true;
                    if let Some(o) = offset {
                        self.offset = o;
                    }
                    self.advancing = match g {
                        Gesture::Tap(cx, cy) => {
                            new_touch
                                && touch.is_some_and(|(x, y)| {
                                    (x - cx) * (x - cx) + (y - cy) * (y - cy) <= 0x3FF
                                })
                        }
                        // `TouchDeltaX` : x courant − x du relevé d'avant ; le stylet qui vient
                        // de se poser ne glisse pas encore (relevé : le tour du premier contact
                        // n'avance pas).
                        Gesture::Swipe => match (touch, prev) {
                            (Some((x, _)), Some((px, _))) => x - px >= 10,
                            _ => false,
                        },
                    };
                    // Le geste fait : le bouton caché (`MovieButtonHide`).
                    if self.advancing {
                        self.buttons[b] = false;
                    }
                }
                tour.cues = cues(self.movie, self.frame_index).to_vec();
                // A, B ou Start (masque 0xB), ou un toucher neuf : un film sautable s'arrête.
                let step = if self.skippable && (pressed & 0xB != 0 || new_touch) {
                    -1
                } else if !self.advancing {
                    1
                } else if self.frame_index == self.frames {
                    0
                } else {
                    self.frame_index += 1;
                    tour.advance = true;
                    1
                };
                tour.step = Some(step);
                // Le pas du haut puis du bas vers 0 se fait encore au tour qui finit le film.
                brightness_step(&mut self.level, 0, 0, 1, 1);
                self.pending[0] = self.level;
                brightness_step(&mut self.level, 0, 0, 1, 1);
                self.pending[1] = self.level;
                if step != 1 {
                    self.closing = Some(step);
                }
            }
            Some(result) => {
                // Le fondu de sortie : le bas puis le haut ; fini quand le haut était déjà là.
                let target = if self.movie == OPENING_FILM { 16 } else { -16 };
                let period = if self.movie == OPENING_FILM { 16 } else { 1 };
                brightness_step(&mut self.level, 0, target, period, 1);
                self.pending[1] = self.level;
                let arrived = brightness_step(&mut self.level, 0, target, period, 1);
                self.pending[0] = self.level;
                if arrived {
                    tour.done = Some(result);
                }
            }
        }
        tour
    }

    /// Les luminosités (haut, bas) écrites jusqu'ici : visibles au tour suivant.
    pub fn brightness(&self) -> [i8; 2] {
        self.pending
    }

    /// Images déjà lues.
    pub fn frame_index(&self) -> u32 {
        self.frame_index
    }

    /// Le film avance (faux : il attend le geste d'un bouton).
    pub fn advancing(&self) -> bool {
        self.advancing
    }
}
