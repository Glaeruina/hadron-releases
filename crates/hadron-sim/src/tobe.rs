//! L'écran « à suivre » (`ToBeContinuedScreenRun`, état du jeu `0x14` : `PlayMovie 7` au jour 21
//! dans `player_room`), sa logique, tour par tour (12.6, T, EXP-073) `[CRA][code lu ; CONFIRMÉ
//! EXP-073 : tobe21_yes, tobe21_no]`.
//!
//! Image : la fin d'un épisode de série. L'écran du haut annonce « On to the Grand Battles! »
//! (le logo glisse en place), puis s'éteint ; en bas, une boîte s'ouvre et demande « Save? » avec
//! *No* et *Yes*. *Yes* enregistre la partie (un cube tourne pendant l'écriture) ; ensuite, ou
//! après *No*, l'écran s'éteint et le jeu repart du film d'ouverture.
//!
//! Un tour (une image) fait dans l'ordre (`TobeScreenStep`) : le fondu, l'appel différé, les
//! effets des sprites (le logo, le curseur, les boutons), l'effet du cadre de la boîte, puis
//! **si rien ne court** (`+0`, aucune tâche en cours) le pas de l'état (`+0xC`) :
//! 0. 60 images, puis le son `SEQ_SE_TITLE_BGM` ;
//! 1. 240 images, puis le logo glisse en place ;
//! 2. 6 images, puis le son `se_title_app` ;
//! 3. 300 images, puis l'écran du haut au noir (20 images ; fini, le logo caché) ;
//! 4. 60 images, puis le cadre de la boîte s'ouvre (ouvert : la question et les boutons) ;
//! 5. la question : le stylet sur un bouton, ou la croix (bascule), A (valide), B (*No*) ;
//! 6. l'enregistrement : fini, le fondu de sortie.
//!
//! Les compteurs ne courent que pendant les tours libres (`+0x10`, compté par le pas d'état).

use crate::bg_effect::{BgEffects, state as bg};
use crate::garage::Fade;
use crate::garage::top::Sprite;
use crate::garage::top::bits::{EFFECT, IN, SHOWN};

/// Les touches lues (`g_pad + 2`, les appuis neufs).
mod keys {
    pub const A: u16 = 0x1;
    pub const B: u16 = 0x2;
    pub const RIGHT: u16 = 0x10;
    pub const LEFT: u16 = 0x20;
}

/// Les sons communs (`SoundCommonSePlay(1, n)`).
pub mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
}

/// Les sons nommés de l'écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// Un son commun (`SoundCommonSePlay(1, n)`).
    Common(u8),
    /// `PlaySoundA("SEQ_SE_TITLE_BGM")` (fin de l'état 0).
    TitleBgm,
    /// `SoundCuePlayByName(10, 4, "se_title_app")` (fin de l'état 2).
    TitleApp,
}

/// Le texte de la boîte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// « Save? » (`TobeWriteQuestion`).
    Question,
    /// « Saving... » (`TobeWriteSaving`).
    Saving,
}

/// Le masque du cadre de la boîte (BG3 du moteur B) et la durée de son zoom
/// (`BgEffectOpen(1, 8, 10, 8, 0)`).
const FRAME_MASK: u32 = 8;
const FRAME_LENGTH: i32 = 10;
/// L'attente entre un choix et son effet (`DelayedCallStart(…, 10)`).
const DELAY: i32 = 10;
/// Les temps des états 0 à 4 : l'état passe au suivant quand le compteur les dépasse.
const WAITS: [i32; 5] = [60, 240, 6, 300, 60];
/// Le logo (`TobeSpritesInit` : `+0xEC`, cellule 4) : sa place de départ (fx32 `0x180000`,
/// `0x60000` : hors de l'écran, à droite), et celle où il glisse (`0x02151DA4` : la cible
/// `0x80000`, `0x60000` de la table, en 10 images).
const LOGO: ((i32, i32), (i32, i32)) = ((384 << 12, 96 << 12), (128 << 12, 96 << 12));
pub const LOGO_CELL: i32 = 4;
/// Les places des deux boutons (`0x02151C68`) et la moitié du rectangle du stylet
/// (`TouchHitCellPair56x20`).
pub const BUTTONS: [(i32, i32); 2] = [(80, 120), (176, 120)];
const TOUCH_HALF: (i32, i32) = (28, 10);

/// Les fondus de la table `0x021576DC` (`TobeFadeStart`) : écrans touchés (bas, haut), durée,
/// départ (`None` : la luminosité laissée par l'écran d'avant), arrivée, et ce que fait la fin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FadeKind {
    /// 1 : les deux écrans au noir en 5 images ; fini, l'écran est fini.
    Out,
    /// 2 : l'entrée, en 5 images ; fini, le compteur remis à 0.
    In,
    /// 3 : l'écran du haut au noir en 20 images ; fini, le logo caché.
    Top,
}

/// L'écran « à suivre » (`0x2258` octets) : ce que lit sa logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tobe {
    /// `+0` : les touches et l'état sont lus ; `+4` : les tâches en cours ; `+8` : fini.
    pub idle: bool,
    pub busy: i32,
    pub done: bool,
    /// `+0xC` : l'état (0 à 6) ; `+0x10` : son compteur ; `+0x14` : le choix (1 : *Yes*).
    pub state: i32,
    pub counter: i32,
    pub choice: i32,
    /// Le fondu (`+0x2034`) et sa sorte ; la luminosité des deux écrans (haut, bas).
    pub fade: Fade,
    kind: FadeKind,
    screens: (bool, bool),
    pub brightness: [i32; 2],
    /// L'appel différé (`+0x205C`) : son attente.
    pub delayed: Option<i32>,
    /// L'effet du cadre de la boîte (`g_bgEffect`, écran 1, BG3).
    pub bg: BgEffects,
    /// Le logo (haut), les deux boutons (*No*, *Yes*) et le curseur (bas) ; le nombre de poses
    /// de la séquence du curseur (chaque pose relance son animation).
    pub logo: Sprite,
    pub buttons: [Sprite; 2],
    pub pointer: Sprite,
    pub pointer_posed: u32,
    /// Le texte de la boîte (`None` : rien d'écrit).
    pub text: Option<Text>,
    /// Le cube qui tourne pendant l'enregistrement (`VersusCube`, sur l'écran du bas).
    pub cube: bool,
    /// La partie à enregistrer à ce tour (`SaveGameStateSet(2)`, `SaveGameBlockWrite(0)`).
    pub save_now: bool,
    /// Les tours d'enregistrement qui restent (l'état 6 attend `BackupIsIdle`).
    saving: i32,
    /// Les sons demandés à ce tour.
    pub sounds: Vec<Sound>,
    /// Le stylet posé à ce tour (pixels de l'écran du bas) et le stylet tenu ; posés par
    /// l'appelant avant [`Tobe::step`].
    pub touch_down: Option<(i32, i32)>,
    pub touch_held: bool,
}

/// Les tours de l'état 6 qui attendent la fin de l'écriture (`BackupIsIdle`), celui du choix
/// compris (relevé `tobe21_yes` : 177, de l'image 1 137 à 1 486). Une durée du matériel ; la
/// console n'y fait qu'un tour toutes les deux images (l'écriture la fige), ce que le client
/// n'imite pas (les défauts de la console).
// décision : une durée fixe, celle de l'écriture de la puce, mesurée (minutage de la console, non
// calculé).
pub const SAVE_TOURS: i32 = 177;

impl Tobe {
    /// `TobeScreenInit` : le fondu d'entrée depuis la luminosité `brightness` laissée par
    /// l'écran d'avant (`GetSavedBrightnessA`), l'état 0.
    pub fn new(brightness: i32) -> Self {
        let mut t = Self {
            idle: false,
            busy: 0,
            done: false,
            state: 0,
            counter: 0,
            choice: 0,
            fade: Fade {
                active: false,
                value: 0,
                time: 0,
                duration: 0,
                start: 0,
                target: 0,
                end: None,
            },
            kind: FadeKind::In,
            screens: (true, true),
            brightness: [brightness; 2],
            delayed: None,
            bg: BgEffects::default(),
            logo: Sprite::at(384, 96, LOGO_CELL),
            buttons: [
                Sprite::at(BUTTONS[0].0, BUTTONS[0].1, 0),
                Sprite::at(BUTTONS[1].0, BUTTONS[1].1, 0),
            ],
            pointer: Sprite::at(0, 0, 0),
            pointer_posed: 0,
            text: None,
            cube: false,
            save_now: false,
            saving: 0,
            sounds: Vec::new(),
            touch_down: None,
            touch_held: false,
        };
        t.start_fade(FadeKind::In, brightness);
        t
    }

    /// `TobeBusyBegin`, `TobeBusyEnd`.
    fn begin(&mut self) {
        self.busy += 1;
        self.idle = false;
    }

    fn end(&mut self) {
        self.busy -= 1;
        if self.busy < 1 {
            (self.busy, self.idle) = (0, true);
        }
    }

    /// `TobeFadeStart` : la luminosité courante posée tout de suite sur les écrans touchés.
    fn start_fade(&mut self, kind: FadeKind, saved: i32) {
        let (screens, duration, start, target) = match kind {
            FadeKind::Out => ((true, true), 5, 0, -16),
            FadeKind::In => ((true, true), 5, saved, 0),
            FadeKind::Top => ((false, true), 0x14, 0, -16),
        };
        // La luminosité courante (`+0x2038`) reste celle du fondu d'avant, sauf à l'entrée (la
        // luminosité laissée par l'écran d'avant) ; c'est elle qui est écrite tout de suite.
        let value = if kind == FadeKind::In {
            start << 12
        } else {
            self.fade.value
        };
        self.fade = Fade {
            active: true,
            value,
            time: 0,
            duration,
            start: start << 12,
            target: target << 12,
            end: None,
        };
        (self.kind, self.screens) = (kind, screens);
        self.write_brightness();
        self.begin();
    }

    /// La luminosité du fondu écrite sur ses écrans (`SetBrightnessA` le haut, `B` le bas).
    fn write_brightness(&mut self) {
        let v = self.fade.value >> 12;
        if self.screens.1 {
            self.brightness[0] = v;
        }
        if self.screens.0 {
            self.brightness[1] = v;
        }
    }

    /// `TobeFrameEffectStart(0x400)` : le cadre s'ouvre.
    fn open_frame(&mut self) {
        self.bg.open(bg::OPEN, FRAME_LENGTH, FRAME_MASK);
        self.begin();
    }

    /// `TobeButtonsSetLit` et `TobeCursorPlace` : le bouton visé allumé (cellules 1 et 2 pour
    /// *No*, 0 et 3 pour *Yes*), le curseur posé dessus, sa séquence relancée.
    fn aim(&mut self) {
        let yes = self.choice != 0;
        self.buttons[0].cell = i32::from(!yes);
        self.buttons[1].cell = if yes { 3 } else { 2 };
        self.pointer.pos = self.buttons[usize::from(yes)].pos;
        self.pointer_posed += 1;
    }

    /// `TobeButtonsShow` : montrés, le choix sur *Yes* (`TobeChoiceReset`) ; ou cachés.
    fn show_buttons(&mut self, on: bool) {
        if on {
            self.choice = 1;
            self.aim();
        }
        for s in self.buttons.iter_mut().chain([&mut self.pointer]) {
            if on {
                s.flags |= SHOWN;
            } else {
                (s.flags, s.pulse) = (0, None);
            }
        }
    }

    /// Un tour : `pressed` les touches appuyées à ce tour, `frames` ses images.
    pub fn step(&mut self, pressed: u16, frames: i32) {
        self.sounds.clear();
        self.save_now = false;
        // `TobeFadeStep` : fini, sa tâche se ferme, puis son rappel.
        if self.fade.active {
            let over = crate::ready::fade_step(&mut self.fade);
            self.write_brightness();
            if over {
                self.end();
                match self.kind {
                    FadeKind::Out => {
                        self.done = true;
                        self.begin();
                    }
                    FadeKind::In => self.counter = 0,
                    FadeKind::Top => self.logo.flags = 0,
                }
            }
        }
        // `TobeDelayedCallStep`.
        if let Some(wait) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                self.delayed = None;
                self.chosen();
                self.end();
            }
        }
        // `TobeSpritesTweensStep` : le glissement du logo, la pulsation du curseur (finie, sa
        // séquence repart), celles des boutons.
        if self.logo.flags & (EFFECT | IN) == EFFECT | IN {
            self.logo.slide(LOGO.0, LOGO.1, frames);
        }
        if self.pointer.pulse_step(frames) {
            self.pointer_posed += 1;
        }
        for b in &mut self.buttons {
            b.pulse_step(frames);
        }
        // `TobeBgEffectsStep`.
        self.bg.step(1);
        match self.bg.state(FRAME_MASK) {
            bg::CLOSED => {
                self.end();
                if self.state == 5 {
                    self.open_frame();
                }
            }
            bg::OPENED => {
                self.end();
                if self.state == 5 {
                    self.show_buttons(true);
                    self.text = Some(Text::Question);
                }
            }
            _ => {}
        }
        if self.idle {
            self.state_step(pressed);
        }
        (self.touch_down, self.touch_held) = (None, false);
    }

    /// `TobeStateStep`.
    fn state_step(&mut self, pressed: u16) {
        match self.state {
            0..=4 => {
                self.counter += 1;
                if self.counter <= WAITS[self.state as usize] {
                    return;
                }
                self.counter = 0;
                self.state += 1;
                match self.state {
                    1 => self.sounds.push(Sound::TitleBgm),
                    // `SpriteObjStartEffect(0x400)` : montré, le glissement en place.
                    2 => self.logo.effect(IN),
                    3 => self.sounds.push(Sound::TitleApp),
                    4 => self.start_fade(FadeKind::Top, 0),
                    _ => self.open_frame(),
                }
            }
            5 => self.input(pressed),
            6 => {
                // `TobeStateSaving` : l'écriture finie (`BackupIsIdle`), le fondu de sortie.
                self.saving -= 1;
                if self.saving < 1 {
                    self.start_fade(FadeKind::Out, 0);
                }
            }
            _ => {}
        }
    }

    /// `TobeStateQuestion`, `TobeInput` : le stylet sur un bouton le vise et le valide ; sinon
    /// (stylet levé) la croix bascule, A valide, B vise *No* et valide.
    fn input(&mut self, pressed: u16) {
        let hit = self.touch_down.and_then(|(x, y)| {
            BUTTONS.iter().position(|&(bx, by)| {
                (bx - TOUCH_HALF.0..bx + TOUCH_HALF.0).contains(&x)
                    && (by - TOUCH_HALF.1..by + TOUCH_HALF.1).contains(&y)
            })
        });
        if let Some(k) = hit {
            self.choice = k as i32;
            self.aim();
        } else if self.touch_held {
            return;
        } else if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            self.choice ^= 1;
            self.sounds.push(Sound::Common(sounds::MOVE));
            self.aim();
            return;
        } else if pressed & keys::B != 0 {
            self.choice = 0;
            self.aim();
        } else if pressed & keys::A == 0 {
            return;
        }
        self.delayed = Some(DELAY);
        self.begin();
        // Le bouton choisi et le curseur pulsent (`SpriteObjStartEffect(0x80000)`).
        for s in [
            &mut self.buttons[(self.choice != 0) as usize],
            &mut self.pointer,
        ] {
            s.flags |= SHOWN;
            s.pulse = Some(None);
        }
        self.sounds.push(Sound::Common(if self.choice == 0 {
            sounds::BACK
        } else {
            sounds::OK
        }));
    }

    /// `TobeChosen` : *No*, le fondu de sortie ; *Yes*, le cube, boutons et curseur cachés,
    /// « Saving... », l'état 6 et la partie enregistrée.
    fn chosen(&mut self) {
        if self.choice == 0 {
            self.start_fade(FadeKind::Out, 0);
        } else {
            self.cube = true;
            self.show_buttons(false);
            self.text = Some(Text::Saving);
            self.state = 6;
            self.save_now = true;
            self.saving = SAVE_TOURS;
        }
    }
}
