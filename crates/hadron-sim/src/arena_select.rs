//! Le choix de l'arène du combat libre de la borne (12.5, EXP-073 ; fiche
//! `docs/re/systems/combat-libre.md`) : sa logique, tour par tour `[CRA][code lu]`.
//!
//! Image : un présentoir de vignettes, trois par rangée, deux rangées visibles. La première
//! case est *Random Select* (`stage999`) ; les autres sont les arènes que la partie possède. La
//! croix promène un cadre ; A choisit (une courte annonce, puis le noir) ; B demande « quitter ? ».
//!
//! En vrai : `ArenaSelectStep` (un tour = 2 images) fait le fondu, l'appel différé, les effets
//! de fond des plans du bas, puis l'état (`+0x14`) **si aucun effet ne court** (`+8`), comme
//! l'écran d'avant-combat ([`crate::ready`]). Ici, la logique seule, à la manette : la scène
//! 3D, les sprites, les textes et le stylet viennent avec le dessin.

use crate::adventure::{Pad, keys};
use crate::bg_effect::{BgEffects, state as bg};
use crate::garage::customize::TouchRepeat;
use crate::garage::top::Sprite;
use crate::garage::top::bits::{EFFECT, IN, OUT, SHOWN};
use crate::garage::{Fade, Touch};
use crate::rand::Rand;
use crate::ready::fade_step;
use crate::sound::SoundRequest;

/// La répétition des menus (`PadMenuUp` … : premier coup à 28 images de tenue, puis toutes
/// les 8).
const REPEAT: (u16, u16) = (8, 20);

/// Les sons communs (`SoundCommonSePlay(1, n)`) : 7 valider, 8 annuler, 9 déplacer, 14
/// l'arène annoncée.
mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
    pub const DECIDED: u8 = 14;
}

/// Les états (`+0x14`) hors réseau : 1 le choix, 5 l'arène annoncée, 6 la question
/// « quitter ? », 7 la sortie confirmée.
pub mod state {
    pub const CHOOSE: i32 = 1;
    pub const DECIDED: i32 = 5;
    pub const QUIT_ASK: i32 = 6;
    pub const QUIT: i32 = 7;
}

/// Les résultats rendus à `UpperLoopStatePrebattleMenu` (`+0x10`) : 1 une arène choisie, 2 la
/// sortie.
pub mod result {
    pub const CHOSEN: i32 = 1;
    pub const QUIT: i32 = 2;
}

/// Les deux boutons du bas (`ArenaSelectBackBtnStep`, `ArenaSelectConfirmBtnStep`) : la place
/// de repos, sous l'écran, et la place montrée (pixels) ; la cellule de repos et la pressée.
pub const BACK: ([(i32, i32); 2], [i32; 2]) = ([(64, 208), (64, 180)], [7, 8]);
pub const CONFIRM: ([(i32, i32); 2], [i32; 2]) = ([(192, 208), (192, 180)], [9, 10]);

/// Les effets d'une flèche de défilement (`ArenaSelectArrowSetAnim`) : `0x800` un appui (elle
/// pulse), `0x1000` une tenue (dix tours).
const ARROW_PRESS: u32 = 0x800;
const ARROW_HELD: u32 = 0x1000;
/// Les zones de la répétition du stylet tenu (`TouchHoldRepeatStart(3)`, `(4)`).
const ZONE_UP: u8 = 3;
const ZONE_DOWN: u8 = 4;

/// Une flèche de défilement (`+0x558` celle du haut, en (128 ; 40) ; `+0x62C` celle du bas, en
/// (128 ; 176)) `[CRA][code lu ; CONFIRMÉ EXP-073 : film free_many]`.
///
/// Image : un petit triangle qui flotte. Un appui le fait gonfler un instant ; tenu, il vibre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrow {
    /// Les drapeaux (montrée, effet en cours, `0x800`, `0x1000`), la place et la pulsation.
    pub sprite: Sprite,
    /// L'animation jouée : 0 le repos (`up_idol`, `down_idol`), 1 l'appui (`…_trg`), 2 la tenue
    /// (`…_repeat`) ; et le nombre de fois où une animation a été posée (chaque pose la relance).
    pub anim: u8,
    pub posed: u32,
    /// `+0x30` : les tours qui restent à l'effet « tenue ».
    pub hold: i32,
}

impl Arrow {
    /// `ArenaSelectArrowSetAnim(…, 0x400)` : l'animation de repos, depuis son début.
    fn idle(&mut self) {
        (self.anim, self.posed) = (0, self.posed + 1);
        // (`SpriteTweenStop` : une pulsation en cours repart de zéro.)
        if self.sprite.pulse.is_some() {
            self.sprite.pulse = Some(None);
        }
    }

    /// `…(…, 0x800)` : l'appui.
    fn press(&mut self) {
        self.sprite.flags = SHOWN | EFFECT | ARROW_PRESS;
        self.sprite.pulse = Some(None);
        (self.anim, self.posed) = (1, self.posed + 1);
    }

    /// `…(…, 0x1000)` : la tenue, dix tours.
    fn held(&mut self) {
        self.sprite.flags = SHOWN | EFFECT | ARROW_HELD;
        self.sprite.pulse = None;
        self.hold = 10;
        (self.anim, self.posed) = (2, self.posed + 1);
    }

    /// `ArenaSelectArrowsShow` : cachée, ou montrée au repos.
    fn show(&mut self, on: bool) {
        self.sprite.flags = if on { SHOWN } else { 0 };
        self.sprite.pulse = None;
        if on {
            self.idle();
        }
    }

    /// `ArenaSelectArrowStep` : l'effet avance ; vrai au tour où il finit (retour au repos).
    fn step(&mut self, frames: i32) -> bool {
        let flags = self.sprite.flags;
        if flags & EFFECT == 0 {
            return false;
        }
        let done = if flags & ARROW_PRESS != 0 {
            self.sprite.pulse_step(frames)
        } else if flags & ARROW_HELD != 0 {
            self.hold -= 1;
            self.hold < 0
        } else {
            false
        };
        if done {
            self.hold = 0;
            self.sprite.flags &= !(ARROW_PRESS | ARROW_HELD | EFFECT);
            self.idle();
        }
        done
    }
}

/// La case de *Random Select* et le critère de son tirage (`PartRandomPick(0xC, 3, 0x1C)`).
pub const RANDOM_CELL: &str = "stage999";
pub const RANDOM_RULE: u32 = 0x1C;

/// Le sens d'un effet de fond : `0x400` ouvre, `0x800` ferme.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Open,
    Close,
}

/// Ce que lance l'appel différé (10 images après la validation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delayed {
    /// `ArenaSelectDelayedConfirm` : l'arène fixée, l'état 5.
    Confirm,
    /// `ArenaSelectDelayedQuitAsk` : l'état 6, la question.
    QuitAsk,
    /// `ArenaSelectDelayedQuitConfirmed` : l'état 7.
    QuitConfirmed,
    /// `ArenaSelectDelayedQuitBack` : retour à l'état 1.
    QuitBack,
}

/// Le texte du bas (messages système) : l'invite `0x167`, l'annonce `0x16A`, la question `0x7A`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Text {
    #[default]
    None,
    Prompt,
    Decided,
    QuitAsk,
}

/// Une case : le nom de fichier de l'arène, et si elle est possédée et utilisable
/// (`PartInfoIsOwnedUsable`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaCell {
    pub file: String,
    pub usable: bool,
}

/// L'écran (`ArenaSelectState`, `0xA9A0` octets) : les champs que lit sa logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaSelect {
    /// Les cases, *Random Select* en tête (`+0x28` leur nombre).
    pub cells: Vec<ArenaCell>,
    /// Les arènes que *Random Select* peut tirer, dans l'ordre du catalogue.
    pub random: Vec<String>,
    /// `+8` prêt (aucun effet en cours), `+0xC` les effets en cours, `+0x10` le résultat,
    /// `+0x14` l'état.
    pub ready: bool,
    pub effects: i32,
    pub result: i32,
    pub state: i32,
    /// `+0x1C` la colonne (0 à 2), `+0x20` la rangée dans la fenêtre (0 ou 1), `+0x24` la
    /// première rangée montrée.
    pub column: i32,
    pub row: i32,
    pub scroll: i32,
    /// `+0x2C` les cases de la dernière rangée si elle est incomplète (0 sinon), `+0x30` le
    /// nombre de rangées.
    pub rest: i32,
    pub rows: i32,
    /// `+0x34` : le stylet a retouché la case sous le cadre (vaut A ; jamais remis à 0).
    pub same_cell: bool,
    /// `+0x3A8` : le cadre est en haut à gauche de la fenêtre.
    pub random_mark: bool,
    /// Le fondu (`+0x4888`) et le résultat que pose sa fin.
    pub fade: Fade,
    pub fade_result: Option<i32>,
    /// L'appel différé (`+0x188`) et ses images restantes.
    pub delayed: Option<(Delayed, i32)>,
    /// Les effets de fond du bas (`g_bgEffect`, écran 1 : BG1 défile, BG2 le présentoir,
    /// BG3 la boîte du message).
    pub bg: BgEffects,
    /// `+0x9D88` : les tours d'annonce restants (état 5).
    pub wait: i32,
    /// `+0x9D78` : l'arène choisie (tirée, pour *Random Select*).
    pub chosen: Option<String>,
    /// L'arène montrée en 3D sur l'écran du haut (`HubSceneSwapShownPartReset`).
    pub shown: String,
    /// Le texte du bas, et l'interface (cadre, flèches, vignettes) montrée ou cachée.
    pub text: Text,
    pub ui_shown: bool,
    /// Les boutons *Back* et *Confirm* (`+0x700`, `+0x7D4`).
    pub back: Sprite,
    pub confirm: Sprite,
    /// Les vignettes montrées (`ArenaSelectPageFill` les montre, `ArenaSelectUiShow(0)` les
    /// cache) ; le bandeau (`+0xA50`, montré avec l'interface, jamais recaché hors réseau).
    pub thumbs_shown: bool,
    pub banner: bool,
    /// Le nombre de fois où le cadre a été montré (`ArenaSelectCursorShow` : chaque fois, son
    /// animation repart).
    pub frame_posed: u32,
    /// Les sons demandés et les tirages rendus à ce tour.
    pub sounds: Vec<SoundRequest>,
    pub draws: Vec<u16>,
    /// Les deux flèches de défilement (haut, bas), montrées s'il y a plus de deux rangées.
    pub arrows: [Arrow; 2],
    /// Le stylet (pixels de l'écran du bas) ; posé par l'appelant avant [`ArenaSelect::step`],
    /// qui l'efface. La répétition du stylet tenu sur une flèche (`+0x198`).
    pub touch: Touch,
    pub repeat: TouchRepeat,
    /// Amélioration PC (13.6, l'écran au large, posé par l'appelant) : ce que la souris désigne (une
    /// case ; déjà visée, elle vaut A ; la molette, des rangées), pris au tour ; la première des
    /// [`WIDE_ROWS`] rangées montrées ; *No* choisi à la question, dont les réponses sont côte à
    /// côte (la DS n'en a pas : A sort, B revient).
    pub wide: bool,
    pub picked: Option<crate::garage::Pick>,
    pub wide_top: i32,
    pub no: bool,
}

/// Les rangées que l'écran au large montre (la DS : 2).
pub const WIDE_ROWS: i32 = 5;

impl ArenaSelect {
    /// `ArenaSelectInit` (demande de mode 1, l'écran choisit) : `arenas` les arènes listées
    /// (`PartInfoGetByListPositionByFlags(0xC, 3, 0, n)`), `random` celles du tirage ; l'état
    /// 1, le fond 1 qui défile, le présentoir qui s'ouvre, le fondu d'entrée 3.
    pub fn new(arenas: Vec<ArenaCell>, random: Vec<String>) -> Self {
        let mut cells = vec![ArenaCell {
            file: RANDOM_CELL.to_owned(),
            usable: false,
        }];
        cells.extend(arenas);
        // `ArenaSelectListSetCount` : les rangées de trois, la dernière peut-être incomplète.
        let count = cells.len() as i32;
        let rest = count % 3;
        let mut s = Self {
            cells,
            random,
            ready: false,
            effects: 0,
            result: 0,
            state: state::CHOOSE,
            column: 0,
            row: 0,
            scroll: 0,
            rest,
            rows: count / 3 + i32::from(rest > 0),
            same_cell: false,
            random_mark: true,
            fade: Fade::default(),
            fade_result: None,
            delayed: None,
            bg: BgEffects::default(),
            wait: 0,
            chosen: None,
            shown: RANDOM_CELL.to_owned(),
            text: Text::None,
            ui_shown: false,
            back: Sprite::at(BACK.0[0].0, BACK.0[0].1, BACK.1[0]),
            confirm: Sprite::at(CONFIRM.0[0].0, CONFIRM.0[0].1, CONFIRM.1[0]),
            // (`ArenaSelectInit` : `ArenaSelectPageFill` charge et montre les vignettes.)
            thumbs_shown: true,
            banner: false,
            frame_posed: 0,
            sounds: Vec::new(),
            draws: Vec::new(),
            arrows: [40, 176].map(|y| Arrow {
                sprite: Sprite::at(128, y, 0),
                ..Arrow::default()
            }),
            touch: Touch::default(),
            repeat: TouchRepeat::default(),
            wide: false,
            picked: None,
            wide_top: 0,
            no: false,
        };
        // `ArenaSelectBgOpenAll` : le fond 1 défile, le présentoir (BG2) s'ouvre.
        s.scroll_bg1(Way::Open);
        s.zoom(4, Way::Open);
        // Les deux boutons montent (`ArenaSelectConfirmBtnEffect(0x400)`, `…BackBtnEffect`).
        s.confirm.effect(IN);
        s.back.effect(IN);
        s.start_fade(3);
        s
    }

    /// `ArenaSelectBusyInc`.
    fn begin(&mut self) {
        self.effects += 1;
        self.ready = false;
    }

    /// `ArenaSelectBusyDec`.
    fn end(&mut self) {
        self.effects -= 1;
        if self.effects < 1 {
            self.effects = 0;
            self.ready = true;
        }
    }

    /// `ArenaSelectBgScrollStart` : le fond 1 glisse en 5 vers sa place ouverte (0) ou fermée
    /// (0x20), depuis sa place courante (0x20 au départ, `ArenaSelectBg1ScrollReset`).
    fn scroll_bg1(&mut self, way: Way) {
        let from = self.bg.scrolled[1].unwrap_or(0x20);
        let to = if way == Way::Open { 0 } else { 0x20 };
        self.bg.scroll(5, 2, (from, to));
        self.begin();
    }

    /// Le zoom d'un plan en 5 : `mask` 4 le présentoir (BG2), 8 la boîte du message (BG3).
    fn zoom(&mut self, mask: u32, way: Way) {
        let st = if way == Way::Open {
            bg::OPEN
        } else {
            bg::CLOSE
        };
        self.bg.open(st, 5, mask);
        self.begin();
    }

    /// `ArenaSelectFadeStart` (table `0x020AFCD0`) : 1 et 2 vont au noir en 5 tours et posent
    /// le résultat (1 choisie, 2 sortie) ; 3 lève le noir.
    fn start_fade(&mut self, n: u8) {
        let (start, target) = if n == 3 { (-0x10000, 0) } else { (0, -0x10000) };
        self.fade = Fade {
            active: true,
            value: start,
            time: 0,
            duration: 5,
            start,
            target,
            end: None,
        };
        self.fade_result = match n {
            1 => Some(result::CHOSEN),
            2 => Some(result::QUIT),
            _ => None,
        };
        self.begin();
    }

    fn delay(&mut self, what: Delayed) {
        self.delayed = Some((what, 10));
        self.begin();
    }

    fn sound(&mut self, n: u8) {
        self.sounds.push(SoundRequest::Screen(n));
    }

    /// Le rang de la case sous le cadre dans `cells`.
    pub fn cell(&self) -> usize {
        ((self.scroll + self.row) * 3 + self.column) as usize
    }

    /// `ArenaSelectStep` : un tour ; `pad` la manette lue, `frames` les images du tour d'avant
    /// (`FramesSinceLastTick`), `rand` le générateur du jeu.
    pub fn step(&mut self, pad: &mut Pad, frames: i32, rand: &mut Rand) {
        self.sounds.clear();
        self.draws.clear();
        // Le fondu (`ArenaSelectFadeStep`) : fini, un effet de moins, puis son rappel pose le
        // résultat et compte un effet (l'écran ne lit plus rien).
        if fade_step(&mut self.fade) {
            self.end();
            if let Some(r) = self.fade_result.take() {
                self.result = r;
                self.begin();
            }
        }
        // L'appel différé : l'attente perd les images du tour ; fait, un effet de moins.
        if let Some((what, wait)) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                let what = *what;
                self.delayed = None;
                self.call(what, rand);
                self.end();
            }
        }
        self.bg_watch();
        // `ArenaSelectButtonsStep`. Les flèches d'abord : quand l'effet de l'une finit, l'autre
        // reprend son animation de repos au début (elles flottent ensemble).
        let [up, down] = &mut self.arrows;
        match (up.step(frames), down.step(frames)) {
            (true, false) => down.idle(),
            (false, true) => up.idle(),
            _ => {}
        }
        // Les boutons glissent (10 images) ; sa pulsation finie, *Back* reprend sa cellule de
        // repos.
        for (button, places) in [(&mut self.back, BACK.0), (&mut self.confirm, CONFIRM.0)] {
            let [rest, shown] = places.map(|(x, y)| (x << 12, y << 12));
            button.slide(rest, shown, frames);
        }
        if self.back.pulse_step(frames) {
            self.back.cell = BACK.1[0];
        }
        // Un défaut du jeu, imité : `ArenaSelectConfirmBtnStep` appelle
        // `ArenaSelectBackBtnSetCell(9)`, qui n'accepte que 7 et 8 ; *Confirm* garde donc sa
        // cellule pressée après sa pulsation `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de
        // free_quit, la sortie confirmée]`.
        self.confirm.pulse_step(frames);
        // `TouchHoldRepeatUpdate`.
        self.repeat.update(self.touch, frames);
        if self.ready {
            self.run_state(pad);
        }
        self.touch = Touch::default();
        self.picked = None;
        let row = self.scroll + self.row;
        let first = (row + 1 - WIDE_ROWS).max(0);
        self.wide_top = self.wide_top.clamp(first, row.max(first));
    }

    /// `ArenaSelectArrowsShow` : les deux flèches cachées, puis montrées au repos s'il y a plus
    /// de deux rangées.
    fn show_arrows(&mut self, on: bool) {
        let on = on && self.rows > 2;
        for arrow in &mut self.arrows {
            arrow.show(on);
        }
    }

    /// `ArenaSelectTouchArrows` : le stylet sur une flèche montrée (un triangle de 48 pixels de
    /// base : la pointe en haut pour celle du haut, en bas pour l'autre). Posé : un coup, et la
    /// répétition s'arme ; tenu : un coup à chaque battement de la répétition. Rend le sens
    /// (vrai : haut) et si le stylet vient de se poser.
    fn touched_arrow(&mut self) -> Option<(bool, bool)> {
        let t = self.touch;
        if !t.down {
            return None;
        }
        let dx = (t.x - 128).abs();
        if dx > 24 {
            self.repeat.release_if(ZONE_UP);
            self.repeat.release_if(ZONE_DOWN);
            return None;
        }
        let zones = [
            (ZONE_UP, true, (28 + dx..52).contains(&t.y)),
            (ZONE_DOWN, false, (164..188 - dx).contains(&t.y)),
        ];
        for (k, (zone, up, inside)) in zones.into_iter().enumerate() {
            if !self.arrows[k].sprite.shown() {
                continue;
            }
            if inside {
                if !t.was_down {
                    self.repeat.start(zone);
                    return Some((up, true));
                }
                return self.repeat.hit_by(zone).then_some((up, false));
            }
            self.repeat.release_if(zone);
        }
        None
    }

    /// `TouchHitShownBox56x20` : le stylet posé dans le rectangle de 56 × 20 centré sur le bouton
    /// montré.
    fn touched(&self, button: &Sprite) -> bool {
        let (t, (cx, cy)) = (self.touch, (button.pos.0 >> 12, button.pos.1 >> 12));
        t.down
            && !t.was_down
            && button.shown()
            && (cx - 28..cx + 28).contains(&t.x)
            && (cy - 10..cy + 10).contains(&t.y)
    }

    /// `ArenaSelectBackPressed`, `ArenaSelectConfirmPressed` : B ou le stylet sur *Back*, A ou le
    /// stylet sur *Confirm*.
    fn back_pressed(&self, pad: &Pad) -> bool {
        pad.pressed & keys::B != 0 || self.touched(&self.back)
    }

    fn confirm_pressed(&self, pad: &Pad) -> bool {
        pad.pressed & keys::A != 0 || self.touched(&self.confirm)
    }

    /// `ArenaSelectTouchThumb` : la vignette montrée sous le stylet posé (64 × 48 autour de son
    /// centre, `TouchPointInRectFx`).
    fn touched_thumb(&self) -> Option<i32> {
        let Touch { x, y, .. } = self.touch;
        if !self.touch.down || self.touch.was_down {
            return None;
        }
        (0..6).rev().find(|&n| {
            let (cx, cy) = (56 + 72 * (n % 3), 80 + 56 * (n / 3));
            self.thumbs_shown
                && self.scroll * 3 + n < self.cells.len() as i32
                && (cx - 32..cx + 32).contains(&x)
                && (cy - 24..cy + 24).contains(&y)
        })
    }

    /// `SpriteObjStartEffect(0x80000)` sur un bouton : la cellule pressée, la pulsation.
    fn press(button: &mut Sprite, cells: [i32; 2]) {
        button.flags |= SHOWN;
        button.cell = cells[1];
        button.pulse = Some(None);
    }

    /// Ce que fait l'appel différé.
    fn call(&mut self, what: Delayed, rand: &mut Rand) {
        match what {
            Delayed::Confirm => {
                // `ArenaSelectResolveName` : le nom de la case ; *Random Select* tire une arène.
                let random = self.cells[self.cell()].file == RANDOM_CELL;
                let chosen = if random {
                    let draw = rand.draw(self.random.len() as u32);
                    self.draws.push(draw);
                    self.random.get(usize::from(draw)).cloned()
                } else {
                    Some(self.cells[self.cell()].file.clone())
                };
                self.chosen = chosen;
                self.state = state::DECIDED;
                self.wait = 60;
                self.hide_ui();
                // Les deux boutons redescendent (`…BtnEffect(0x800)`) : la pulsation en cours
                // s'arrête là, la cellule pressée reste.
                for button in [&mut self.back, &mut self.confirm] {
                    button.effect(OUT);
                    button.pulse = None;
                }
                // L'arène tirée est montrée en 3D (`ArenaSelectShowChosenArena`).
                if let (true, Some(file)) = (random, &self.chosen) {
                    self.shown = file.clone();
                }
            }
            Delayed::QuitAsk => {
                self.state = state::QUIT_ASK;
                self.no = false;
                self.hide_ui();
            }
            Delayed::QuitConfirmed => self.state = state::QUIT,
            Delayed::QuitBack => {
                self.state = state::CHOOSE;
                self.zoom(8, Way::Close);
                self.text = Text::None;
            }
        }
    }

    /// Le texte effacé, l'interface cachée, le fond 1 et le présentoir qui se ferment
    /// (`ArenaSelectEnterQuitAsk`, et la même suite dans `ArenaSelectDelayedConfirm`).
    fn hide_ui(&mut self) {
        self.text = Text::None;
        self.ui_shown = false;
        self.thumbs_shown = false;
        self.show_arrows(false);
        self.scroll_bg1(Way::Close);
        self.zoom(4, Way::Close);
    }

    /// `ArenaSelectBgEffectWatch` : les effets avancent de 2 ; leurs fins s'enchaînent.
    fn bg_watch(&mut self) {
        self.bg.step(2);
        if matches!(self.bg.state(2), 5 | 6) {
            self.end();
        }
        match self.bg.state(4) {
            // Le présentoir fermé : la boîte du message s'ouvre (annonce ou question).
            bg::CLOSED => {
                self.end();
                if matches!(self.state, state::DECIDED | state::QUIT_ASK) {
                    self.zoom(8, Way::Open);
                }
            }
            // Le présentoir ouvert : l'interface et l'invite reviennent.
            bg::OPENED => {
                self.end();
                if (0..=2).contains(&self.state) {
                    // `ArenaSelectUiShow(1)`, puis `ArenaSelectPageFill`.
                    self.ui_shown = true;
                    self.banner = true;
                    self.thumbs_shown = true;
                    self.show_arrows(true);
                    self.frame_posed += 1;
                    self.text = Text::Prompt;
                }
            }
            _ => {}
        }
        match self.bg.state(8) {
            // La boîte fermée (« non » à la question) : le présentoir revient.
            bg::CLOSED => {
                self.end();
                if self.state == state::CHOOSE {
                    self.scroll_bg1(Way::Open);
                    self.zoom(4, Way::Open);
                }
            }
            // La boîte ouverte : le texte de l'état.
            bg::OPENED => {
                self.end();
                match self.state {
                    0 | 1 => self.text = Text::Prompt,
                    // (`ArenaSelectTextDecided` : l'annonce sonne.)
                    state::DECIDED => {
                        self.text = Text::Decided;
                        self.sound(sounds::DECIDED);
                    }
                    // (`ArenaSelectConfirmBtnShow(1)`, `ArenaSelectBackBtnShow(1)`.)
                    state::QUIT_ASK => {
                        self.text = Text::QuitAsk;
                        self.back.flags |= SHOWN;
                        self.confirm.flags |= SHOWN;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// `ArenaSelectStateDispatch`.
    fn run_state(&mut self, pad: &mut Pad) {
        match self.state {
            state::CHOOSE => {
                let code = self.read_input(pad);
                self.move_cursor(code);
                self.buttons(pad);
            }
            // L'annonce : 60 tours, puis le noir et le résultat 1.
            state::DECIDED => {
                self.wait -= 1;
                if self.wait < 0 {
                    self.start_fade(1);
                }
            }
            // La question : A sort, B revient au choix (le drapeau `+0x34` n'y est pas lu).
            state::QUIT_ASK => {
                let side = |key: u16| self.wide && pad.pressed & key != 0;
                if (side(keys::LEFT) && !self.no) || (side(keys::RIGHT) && self.no) {
                    self.no = !self.no;
                    self.sound(sounds::MOVE);
                } else if self.confirm_pressed(pad) && !self.no {
                    self.delay(Delayed::QuitConfirmed);
                    Self::press(&mut self.confirm, CONFIRM.1);
                    self.sound(sounds::OK);
                } else if self.back_pressed(pad) || self.confirm_pressed(pad) {
                    self.delay(Delayed::QuitBack);
                    Self::press(&mut self.back, BACK.1);
                    self.sound(sounds::BACK);
                }
            }
            state::QUIT => self.start_fade(2),
            _ => {}
        }
    }

    /// `ArenaSelectReadInput` : le stylet d'abord (`ArenaSelectTouchToCode` : une vignette),
    /// sinon la manette : le premier sens qui frappe (appuyé, ou répété).
    fn read_input(&mut self, pad: &mut Pad) -> Move {
        use crate::garage::Pick;
        match self.picked.take() {
            Some(Pick::Line(n)) if n < self.cells.len() => return Move::Cell(n as i32),
            Some(Pick::Step(by)) => {
                let last = self.cells.len() as i32 - 1;
                let to = self.cell() as i32 + 3 * by;
                // (Au bout, la case du bord ; jamais un second clic sur la même.)
                let to = to.clamp(0, last);
                if to != self.cell() as i32 {
                    return Move::Cell(to);
                }
            }
            _ => {}
        }
        // Une flèche touchée fait défiler la fenêtre (codes `0x93` à `0x96`).
        match self.touched_arrow() {
            Some((true, landed)) => return Move::PageUp(landed),
            Some((false, landed)) => return Move::PageDown(landed),
            None => {}
        }
        if let Some(n) = self.touched_thumb() {
            return Move::Thumb(n);
        }
        let mut hit = |key: u16| pad.pressed & key != 0 || pad.repeat(key, REPEAT.1, REPEAT.0);
        if hit(keys::UP) {
            Move::Up(pad.pressed & keys::UP != 0)
        } else if hit(keys::DOWN) {
            Move::Down(pad.pressed & keys::DOWN != 0)
        } else if hit(keys::LEFT) {
            Move::Left
        } else if hit(keys::RIGHT) {
            Move::Right
        } else {
            Move::None
        }
    }

    /// `ArenaSelectCursorMove` puis `ArenaSelectApplyInput` : le cadre avance d'une case ;
    /// gauche et droite passent à la rangée voisine au bord ; haut et bas font défiler la
    /// fenêtre de deux rangées et, **au premier appui seulement**, bouclent d'un bout à l'autre.
    fn move_cursor(&mut self, code: Move) {
        let (mut column, mut row, mut scroll) = (self.column, self.row, self.scroll);
        let mut same = false;
        let count = self.cells.len() as i32;
        let last_scroll = (self.rows - 2).max(0);
        // Sur une dernière rangée incomplète, la colonne est ramenée à sa dernière case.
        let clamp = |column: i32| {
            if self.rest != 0 && self.rest <= column {
                self.rest - 1
            } else {
                column
            }
        };
        match code {
            Move::Left => {
                if column >= 1 {
                    column -= 1;
                } else if scroll != 0 || row != 0 {
                    column = 2;
                    if row < 1 {
                        scroll -= 1;
                    } else {
                        row -= 1;
                    }
                }
            }
            Move::Right => {
                let on_last = scroll >= last_scroll && count - 1 <= (scroll + row) * 3 + column;
                if !on_last {
                    if column < 2 {
                        column += 1;
                    } else {
                        column = 0;
                        if row < 1 {
                            row += 1;
                        } else {
                            scroll += 1;
                        }
                    }
                }
            }
            Move::Up(pressed) => {
                if row >= 1 {
                    row -= 1;
                } else if scroll >= 1 {
                    scroll -= 1;
                } else if self.rows > 1 && pressed {
                    row = 1;
                    scroll = last_scroll;
                    column = clamp(column);
                }
            }
            Move::Down(pressed) => {
                if row < 1 {
                    // La case du dessous existe, ou sa rangée existe (colonne ramenée).
                    if count > (scroll + row + 1) * 3 + column {
                        row += 1;
                    } else if row + 1 < self.rows {
                        row += 1;
                        column = self.rest - 1;
                    }
                } else if scroll < last_scroll {
                    scroll += 1;
                    if scroll >= last_scroll {
                        column = clamp(column);
                    }
                } else if pressed {
                    scroll = 0;
                    row = 0;
                }
            }
            // Une flèche au stylet : la fenêtre défile d'une rangée, le cadre garde sa place
            // dans la fenêtre ; au bout, seul le stylet qui se pose boucle `[CRA][code lu ;
            // CONFIRMÉ EXP-073 : film free_many]`.
            Move::PageUp(landed) => {
                if scroll >= 1 {
                    scroll -= 1;
                } else if self.rows > 1 && landed {
                    row = 1;
                    scroll = last_scroll;
                    column = clamp(column);
                }
            }
            Move::PageDown(landed) => {
                if scroll < last_scroll {
                    scroll += 1;
                    if scroll >= last_scroll {
                        column = clamp(column);
                    }
                } else if landed {
                    scroll = 0;
                    row = 0;
                }
            }
            // Une vignette touchée : le cadre s'y pose ; celle du cadre : elle vaut A (`+0x34`).
            Move::Thumb(n) => {
                if (n % 3, n / 3) == (column, row) {
                    same = true;
                } else {
                    (column, row) = (n % 3, n / 3);
                }
            }
            // Une case désignée au large : la fenêtre de la DS la suit, juste assez.
            Move::Cell(n) => {
                let to = n / 3;
                if n as usize == self.cell() {
                    same = true;
                } else {
                    column = n % 3;
                    scroll = scroll.clamp(to - 1, to).clamp(0, last_scroll);
                    row = to - scroll;
                }
            }
            Move::None => {}
        }
        self.same_cell |= same;
        let moved = (column, row, scroll) != (self.column, self.row, self.scroll);
        let paged = scroll != self.scroll;
        (self.column, self.row, self.scroll) = (column, row, scroll);
        // La page change (`ArenaSelectApplyInput`) : les vignettes rechargées, les flèches
        // remises au repos, puis celle du sens : un appui (premier appui, stylet posé) ou une
        // tenue (répétition) ; gauche et droite ne les animent pas.
        if paged {
            self.show_arrows(true);
            match code {
                Move::Up(true) | Move::PageUp(true) => self.arrows[0].press(),
                Move::Up(false) | Move::PageUp(false) => self.arrows[0].held(),
                Move::Down(true) | Move::PageDown(true) => self.arrows[1].press(),
                Move::Down(false) | Move::PageDown(false) => self.arrows[1].held(),
                _ => {}
            }
        }
        if moved {
            self.sound(sounds::MOVE);
            self.shown = self.cells[self.cell()].file.clone();
            // (`ArenaSelectRandomMarkSet` : le coin de la fenêtre, même défilée.)
            self.random_mark = column == 0 && row == 0;
            self.text = Text::Prompt;
        }
    }

    /// `ArenaSelectButtonsCheck` : B (testé d'abord) mène à la question ; A choisit une case
    /// utilisable, ou *Random Select*.
    fn buttons(&mut self, pad: &Pad) {
        if self.back_pressed(pad) {
            self.delay(Delayed::QuitAsk);
            Self::press(&mut self.back, BACK.1);
            self.sound(sounds::BACK);
        } else if self.confirm_pressed(pad) || self.same_cell {
            let cell = &self.cells[self.cell()];
            if cell.usable || cell.file == RANDOM_CELL {
                self.sound(sounds::OK);
                self.delay(Delayed::Confirm);
                Self::press(&mut self.confirm, CONFIRM.1);
            }
        }
    }

    /// Les mots de l'état que le carnet relève (ligne `AP` de `free_probe.lua`) : prêt, effets,
    /// résultat, état, colonne, rangée, défilement, cases, reste, rangées, `+0x34` ; l'appel
    /// différé (armé, attente) ; `+0x3A8` ; le fondu (actif, valeur, temps) ; `+0x9D88`.
    pub fn words(&self) -> [i64; 18] {
        let (armed, wait) = self.delayed.map_or((0, 0), |(_, w)| (1, w));
        [
            i64::from(self.ready),
            i64::from(self.effects),
            i64::from(self.result),
            i64::from(self.state),
            i64::from(self.column),
            i64::from(self.row),
            i64::from(self.scroll),
            self.cells.len() as i64,
            i64::from(self.rest),
            i64::from(self.rows),
            i64::from(self.same_cell),
            armed,
            i64::from(wait),
            i64::from(self.random_mark),
            i64::from(self.fade.active),
            i64::from(self.fade.value),
            i64::from(self.fade.time),
            i64::from(self.wait),
        ]
    }
}

/// L'entrée lue : un sens ; pour haut et bas, vrai au premier appui (seul lui boucle).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Move {
    None,
    Up(bool),
    Down(bool),
    /// Une flèche de défilement au stylet ; vrai quand il vient de se poser.
    PageUp(bool),
    PageDown(bool),
    /// La vignette n° 0 à 5 de la fenêtre, touchée au stylet.
    Thumb(i32),
    /// La case n° `n`, désignée à la souris au large.
    Cell(i32),
    Left,
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(arenas: usize) -> ArenaSelect {
        let cells = (0..arenas)
            .map(|k| ArenaCell {
                file: format!("stage{:03}", k + 1),
                usable: true,
            })
            .collect();
        ArenaSelect::new(cells, vec!["stage001".to_owned()])
    }

    /// 13.6, au large : chaque case se vise d'un clic, la fenêtre de la DS la montre toujours ; *No*
    /// se choisit à gauche et A revient ; aux écrans de la DS, gauche ne fait rien à la question.
    #[test]
    fn the_wide_screen_picks_any_cell() {
        use crate::garage::Pick;
        for arenas in [1, 3, 4, 13, 46] {
            let mut s = screen(arenas);
            let count = s.cells.len();
            press(&mut s, 0);
            for n in (0..count).rev().chain(0..count) {
                if n == s.cell() {
                    continue;
                }
                s.picked = Some(Pick::Line(n));
                press(&mut s, 0);
                assert_eq!(s.cell(), n, "{arenas} arènes");
                assert!((0..2).contains(&s.row) && s.scroll <= (s.rows - 2).max(0));
                let row = n as i32 / 3;
                assert!((s.wide_top..s.wide_top + WIDE_ROWS).contains(&row));
                assert!(s.state == state::CHOOSE && !s.same_cell);
            }
            s.picked = Some(Pick::Step(-100));
            press(&mut s, 0);
            assert_eq!(s.cell(), 0);
            for (wide, kept) in [(false, false), (true, true)] {
                let mut s = s.clone();
                s.wide = wide;
                press(&mut s, keys::B);
                press(&mut s, 0);
                assert_eq!(s.state, state::QUIT_ASK);
                press(&mut s, keys::LEFT);
                assert_eq!(s.no, kept);
                press(&mut s, keys::A);
                // (Sorti, l'écran n'est plus jamais prêt : pas d'attente sans fin.)
                for _ in 0..40 {
                    s.step(&mut Pad::default(), 2, &mut Rand::from_seed(0));
                }
                let after = if kept { state::CHOOSE } else { state::QUIT };
                assert_eq!(s.state, after, "au large : {wide}");
            }
        }
    }

    /// Un appui neuf sur `key`, joué jusqu'à ce que l'écran soit de nouveau au repos.
    fn press(s: &mut ArenaSelect, key: u16) {
        let mut pad = Pad::default();
        let mut rand = Rand::from_seed(0);
        while !s.ready {
            s.step(&mut pad, 2, &mut rand);
        }
        pad.read(key, 2);
        s.step(&mut pad, 2, &mut rand);
    }

    /// Le stylet posé en (`x`, `y`), l'écran au repos.
    fn touch(s: &mut ArenaSelect, x: i32, y: i32) {
        let mut pad = Pad::default();
        let mut rand = Rand::from_seed(0);
        while !s.ready {
            s.step(&mut pad, 2, &mut rand);
        }
        s.touch = Touch {
            was_down: false,
            down: true,
            x,
            y,
        };
        s.step(&mut pad, 2, &mut rand);
    }

    #[test]
    fn a_touched_thumb_takes_the_frame_and_touched_again_confirms() {
        let mut s = screen(2);
        // La vignette 2 (son centre : 200 ; 80) : le cadre s'y pose, rien n'est validé.
        touch(&mut s, 200, 80);
        assert_eq!((s.column, s.row), (2, 0));
        assert_eq!((s.delayed, s.same_cell), (None, false));
        // Hors de toute vignette et de tout bouton : rien.
        touch(&mut s, 240, 120);
        assert_eq!((s.column, s.delayed), (2, None));
        // La même vignette : elle vaut A.
        touch(&mut s, 231, 103);
        assert_eq!(s.delayed.map(|d| d.0), Some(Delayed::Confirm));
    }

    #[test]
    fn the_stylus_on_back_asks_to_quit() {
        let mut s = screen(2);
        // Le bouton *Back* montré (64 ; 180), un rectangle de 56 × 20 : le bord droit est dehors.
        touch(&mut s, 92, 180);
        assert_eq!(s.delayed, None);
        touch(&mut s, 91, 189);
        assert_eq!(s.delayed.map(|d| d.0), Some(Delayed::QuitAsk));
    }

    #[test]
    fn right_stops_on_the_last_cell_of_a_single_row() {
        // *Random Select* et deux arènes : une rangée, sans boucle.
        let mut s = screen(2);
        for _ in 0..4 {
            press(&mut s, keys::RIGHT);
        }
        assert_eq!((s.column, s.row, s.scroll), (2, 0, 0));
        assert!(!s.random_mark);
    }

    #[test]
    fn down_scrolls_then_wraps_on_a_fresh_press() {
        // 8 cases : trois rangées (3, 3, 2), la fenêtre en montre deux.
        let mut s = screen(7);
        press(&mut s, keys::RIGHT);
        press(&mut s, keys::RIGHT);
        press(&mut s, keys::DOWN);
        assert_eq!((s.column, s.row, s.scroll), (2, 1, 0));
        // La troisième rangée n'a que deux cases : la colonne est ramenée.
        press(&mut s, keys::DOWN);
        assert_eq!((s.column, s.row, s.scroll), (1, 1, 1));
        press(&mut s, keys::DOWN);
        assert_eq!((s.column, s.row, s.scroll), (1, 0, 0));
    }

    #[test]
    fn b_then_a_leaves_with_result_two() {
        let mut s = screen(2);
        press(&mut s, keys::B);
        press(&mut s, keys::A);
        let (mut pad, mut rand) = (Pad::default(), Rand::from_seed(0));
        for _ in 0..40 {
            s.step(&mut pad, 2, &mut rand);
        }
        assert_eq!(s.result, result::QUIT);
    }
}
