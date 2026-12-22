//! L'écran de l'escalier de la survie (`StairsScreenRun`, `ov003` `0x0215457C`) et ses deux
//! afficheurs, le compteur de victoires et le lot (12.5, EXP-073) : la logique, tour par tour
//! `[CRA][code lu ; CONFIRMÉ EXP-073 : surv_quit, surv_win, surv_ten]`.
//!
//! Image : un palier devant la porte du donjon. En haut, un compteur « à volets » comme un
//! vieux réveil (l'ancien chiffre se replie vers le bas, le nouveau se déplie depuis le haut)
//! et la récompense promise ; en bas, une boîte avec deux boutons, *No* et *Yes*.
//!
//! En vrai, un tour (une image) fait dans l'ordre : le fondu, l'appel différé, les pulsations
//! du curseur et des boutons, l'effet du cadre de la boîte, le compteur, le lot, puis les
//! touches **si rien ne court** (`+8`, le compte des tâches en cours). Ici la logique seule ;
//! le dessin est dans le client.

use crate::bg_effect::{BgEffects, state as bg};
use crate::garage::Fade;
use crate::garage::top::Sprite;
use crate::garage::top::bits::SHOWN;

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
    /// Un chiffre commence à se replier ou à se déplier.
    pub const FLAP: u8 = 0xF;
    /// Le compteur passe à la victoire suivante.
    pub const COUNT: u8 = 0x27;
}

/// Les résultats (`demande + 4`).
pub mod result {
    pub const FIGHT: i32 = 1;
    pub const RETREAT: i32 = 2;
}

/// Le masque du cadre de la boîte (BG3 du moteur B) et la durée de son zoom.
const FRAME_MASK: u32 = 8;
const FRAME_LENGTH: i32 = 10;
/// L'attente entre un choix et son effet (`DelayedCallStart(…, 10)`).
const DELAY: i32 = 10;
/// La durée d'un volet du compteur (`SpriteCellTweensUpdate(3, 0x14, …)`) et du lot (`6`).
pub const COUNT_FLAP: i32 = 0x14;
pub const PRIZE_FLAP: i32 = 6;
/// L'échelle verticale d'un volet replié (`AffineScaleMatrices(…, 0x1000, 0x21)`).
pub const FOLDED: i32 = 0x21;
/// Les places des deux boutons (`StairsButtonsInit`) et la moitié du rectangle du stylet
/// (`TouchHitCellPair56x20`).
pub const BUTTONS: [(i32, i32); 2] = [(80, 120), (176, 120)];
const TOUCH_HALF: (i32, i32) = (28, 10);

/// Le sens d'un volet (`SpriteObjStartEffect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flap {
    /// `0x4000` : le chiffre se déplie (échelle verticale de presque 0 à 1) ; fini, il rend 8.
    Unfold,
    /// `0x8000` : le chiffre se replie, puis disparaît ; fini, il rend 9.
    Fold,
}

/// Un chiffre d'un afficheur (un `SpriteObj`) : ce qui compte pour le dessin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Digit {
    pub value: u8,
    /// Montré (bit 2), un effet en cours (bit 3), « déjà replié » (bit `0x400000`, le lot).
    pub shown: bool,
    pub active: bool,
    pub marked: bool,
    /// Le volet en cours et son horloge (`None` : lancé, pas encore parti).
    pub flap: Option<(Flap, Option<i32>)>,
    /// L'échelle verticale du groupe affine (`None` : dessiné sans matrice).
    pub scale: Option<i32>,
}

impl Digit {
    /// `SpriteObjStartEffect(0x4000 ou 0x8000)` : montré, en cours, l'interpolation arrêtée,
    /// sans groupe affine.
    fn start(&mut self, flap: Flap) {
        (self.shown, self.active, self.marked) = (true, true, false);
        self.flap = Some((flap, None));
        self.scale = None;
    }

    /// `SpriteObjShowRange` / `SpriteObjHideRange` (cacher efface tous les drapeaux).
    fn show(&mut self, on: bool) {
        if on {
            self.shown = true;
        } else {
            *self = Self {
                value: self.value,
                ..Self::default()
            };
        }
    }

    /// Le pas d'un sprite dans `SpriteCellTweensUpdate` : au premier pas l'interpolation part
    /// (rien ne bouge) ; ensuite l'horloge avance des images du tour et l'échelle suit la
    /// courbe douce ; à la fin, plus de matrice, et un chiffre replié est caché. Rend 8
    /// (déplié), 9 (replié) ou 1.
    fn step(&mut self, duration: i32, frames: i32) -> i32 {
        let (true, Some((flap, clock))) = (self.active, self.flap) else {
            return 1;
        };
        let Some(time) = clock else {
            self.flap = Some((flap, Some(0)));
            return 1;
        };
        let time = time + frames;
        if time < duration {
            let w = crate::ending::ease(time, duration);
            let part = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
            let (from, to) = match flap {
                Flap::Unfold => (FOLDED, 0x1000),
                Flap::Fold => (0x1000, FOLDED),
            };
            self.scale = Some(part(from, 0x1000 - w) + part(to, w));
            self.flap = Some((flap, Some(time)));
            return 1;
        }
        (self.flap, self.scale, self.active) = (None, None, false);
        match flap {
            Flap::Unfold => 8,
            Flap::Fold => {
                self.shown = false;
                9
            }
        }
    }
}

/// Les chiffres décimaux de `n`, le plus fort d'abord.
fn split<const N: usize>(mut n: i32) -> [u8; N] {
    let mut out = [0u8; N];
    for d in out.iter_mut().rev() {
        *d = (n % 10) as u8;
        n /= 10;
    }
    out
}

/// Le compteur de victoires (`SurviveCountWidget`, `versus/survive_cnt.lz`) : « n Defeated ».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CountWidget {
    pub wins: i32,
    /// Le cadre (« Defeated ») montré.
    pub frame: bool,
    /// Les chiffres courants (cellules 10 à 19, accrochés par le bas) et les nouveaux
    /// (cellules 0 à 9, accrochés par le haut).
    pub digits: [Digit; 3],
    pub new_digits: [Digit; 3],
}

impl CountWidget {
    /// `SurviveCountWidgetSet(1, victoires)` : les chiffres posés, les zéros de tête cachés
    /// (le dernier chiffre toujours montré).
    pub fn set(wins: i32) -> Self {
        let wins = wins.clamp(0, 999);
        let mut w = Self {
            wins,
            frame: true,
            ..Self::default()
        };
        Self::show(&mut w.digits, split(wins));
        w
    }

    /// `SurviveCountWidgetDigitsShow`.
    fn show(digits: &mut [Digit; 3], values: [u8; 3]) {
        let mut seen = false;
        for (k, (d, v)) in digits.iter_mut().zip(values).enumerate() {
            d.value = v;
            seen |= v != 0 || k > 1;
            d.show(seen);
        }
    }

    /// `SurviveCountWidgetCountUp` : le passage de `n` à `n + 1` ; chaque chiffre qui change
    /// replie l'ancien et déplie le nouveau, sans le son des volets (celui du lot seul) ; un seul
    /// son, celui du compte `[CRA][code lu ; CONFIRMÉ EXP-073 : le son de surv_win]`. Rend faux
    /// à 999.
    pub fn count_up(&mut self, sounds: &mut Vec<u8>) -> bool {
        if self.wins >= 999 {
            return false;
        }
        Self::show(&mut self.new_digits, split(self.wins + 1));
        for (old, new) in self.digits.iter_mut().zip(&mut self.new_digits) {
            if old.value == new.value {
                continue;
            }
            if old.shown {
                old.start(Flap::Fold);
            }
            if new.shown {
                new.start(Flap::Unfold);
                new.scale = Some(FOLDED);
            }
        }
        sounds.push(sounds::COUNT);
        true
    }

    /// `SurviveCountWidgetUpdate` : les nouveaux chiffres puis les courants avancent ; rend le
    /// code du dernier chiffre courant fini (9 : replié), sinon 1.
    pub fn update(&mut self, frames: i32) -> i32 {
        for d in &mut self.new_digits {
            d.step(COUNT_FLAP, frames);
        }
        let mut code = 1;
        for d in &mut self.digits {
            let c = d.step(COUNT_FLAP, frames);
            if c != 1 {
                code = c;
            }
        }
        code
    }
}

/// Le lot (`SurvivePrizeWidget`, `versus/survive_prize.lz`) : « Reward $ 0.00 ».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrizeWidget {
    pub wins: i32,
    /// Les sept chiffres du montant (centimes).
    pub digits: [Digit; 7],
    /// Ceux du montant suivant, pendant le changement.
    new_values: [u8; 7],
    /// La marque des milliers (montant de 100 000 et plus) et la place du signe « $ ».
    pub big_mark: bool,
    pub symbol_x: i32,
}

/// La place de base des chiffres du lot (`SurvivePrizeWidgetCreate`, `+0x54`).
pub const PRIZE_BASE_X: i32 = 0x68;

impl PrizeWidget {
    /// `SurvivePrizeWidgetSet(1, victoires)` avec la table des gains de l'ARM9.
    pub fn set(wins: i32, rewards: &[i32; 11]) -> Self {
        let amount = crate::survive::reward(rewards, wins);
        let mut w = Self {
            wins,
            ..Self::default()
        };
        Self::show(&mut w.digits, split(amount.min(9_999_999)));
        w.mark(amount);
        w
    }

    /// `SurvivePrizeWidgetDigitsShow` : les zéros de tête cachés, les trois derniers chiffres
    /// toujours montrés.
    fn show(digits: &mut [Digit; 7], values: [u8; 7]) {
        let mut seen = false;
        for (k, (d, v)) in digits.iter_mut().zip(values).enumerate() {
            seen |= v != 0 || k > 3;
            d.show(seen);
            if seen {
                d.value = v;
            }
        }
    }

    /// La marque et `SurvivePrizeWidgetSymbolPlace` : le signe se colle devant le premier
    /// chiffre (au plus quatre zéros de tête comptés).
    fn mark(&mut self, amount: i32) {
        self.big_mark = amount >= 100_000;
        let zeros = split::<7>(amount.min(9_999_999))
            .iter()
            .take(4)
            .take_while(|&&d| d == 0)
            .count() as i32;
        self.symbol_x = PRIZE_BASE_X + 16 * zeros - if self.big_mark { 0x18 } else { 8 };
    }

    /// `SurvivePrizeWidgetStart` : le montant passe de celui de `n` à celui de `n + 1`, s'ils
    /// diffèrent : le premier chiffre montré commence à se replier.
    pub fn start(&mut self, rewards: &[i32; 11], sounds: &mut Vec<u8>) -> bool {
        let now = crate::survive::reward(rewards, self.wins);
        let next = crate::survive::reward(rewards, self.wins + 1);
        if now > 9_999_998 || now == next {
            return false;
        }
        self.mark(next);
        self.new_values = split(next.min(9_999_999));
        if let Some(d) = self.digits.iter_mut().find(|d| d.shown) {
            d.start(Flap::Fold);
            sounds.push(sounds::FLAP);
        }
        true
    }

    /// `SurvivePrizeWidgetDigitsStep` : la cascade. Un chiffre replié lance le repli du
    /// suivant ; le dernier replié, les chiffres du nouveau montant sont posés et le premier
    /// se déplie ; un chiffre déplié lance le suivant. Rend 4 quand le dernier est déplié.
    pub fn update(&mut self, frames: i32, sounds: &mut Vec<u8>) -> i32 {
        let mut code = 1;
        for i in 0..7 {
            if !self.digits[i].active || self.digits[i].marked {
                continue;
            }
            match self.digits[i].step(PRIZE_FLAP, frames) {
                8 if i < 6 => self.unfold(i + 1, sounds),
                8 => code = 4,
                9 => {
                    if i < 6 {
                        self.digits[i + 1].start(Flap::Fold);
                        sounds.push(sounds::FLAP);
                    } else {
                        Self::show(&mut self.digits, self.new_values);
                        for d in self.digits.iter_mut().filter(|d| d.shown) {
                            (d.shown, d.active, d.marked) = (false, true, true);
                        }
                        if let Some(first) = (0..7).find(|&k| self.digits[k].marked) {
                            self.unfold(first, sounds);
                        }
                    }
                    // Le chiffre replié reste caché, marqué « déjà passé ».
                    let d = &mut self.digits[i];
                    (d.shown, d.active, d.marked) = (false, true, true);
                }
                _ => {}
            }
        }
        code
    }

    fn unfold(&mut self, i: usize, sounds: &mut Vec<u8>) {
        self.digits[i].start(Flap::Unfold);
        self.digits[i].scale = Some(FOLDED);
        sounds.push(sounds::FLAP);
    }
}

/// Ce que lance l'appel différé (10 tours après un choix).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delayed {
    /// `StairsMenuChosen` : *No* ouvre la question, *Yes* part au combat.
    Menu,
    /// `StairsQuitChosen` : *No* revient au menu, *Yes* abandonne.
    Quit,
}

/// Le texte de la boîte (messages communs `0x16C` à `0x16F`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// Le menu : « Start » au premier palier (`0x16C`), « Continue » ensuite (`0x16F`).
    Menu { first: bool },
    /// La question de l'abandon : `0x16D`, ou `0x16E` (6 lignes) quand une récompense est acquise.
    Quit { reward: bool },
}

impl Text {
    /// Le n° du message commun et son nombre de lignes (`MessageBoxWrite`).
    pub fn message(self) -> (usize, i32) {
        match self {
            Self::Menu { first: true } => (0x16C, 4),
            Self::Menu { first: false } => (0x16F, 4),
            Self::Quit { reward: false } => (0x16D, 4),
            Self::Quit { reward: true } => (0x16E, 6),
        }
    }
}

/// L'écran de l'escalier (`StairsScreen`, `0x31E0` octets) : ce que lit sa logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stairs {
    /// Les victoires de la série (`demande + 8`) et la table des gains.
    pub wins: i32,
    rewards: [i32; 11],
    /// `+4` : les touches sont lues ; `+8` : les tâches en cours ; `+0xC` : le résultat.
    pub idle: bool,
    pub busy: i32,
    pub result: i32,
    /// `+0x10` : 0 le menu, 1 la question de l'abandon ; `+0x14` : le curseur (1 : *Yes*).
    pub state: i32,
    pub cursor: i32,
    /// Le fondu (`+0x2054`) et ce que pose sa fin (`None` : l'ouverture).
    pub fade: Fade,
    fade_result: Option<i32>,
    delayed: Option<(Delayed, i32)>,
    /// L'effet du cadre de la boîte (`g_bgEffect`, écran 1, BG3).
    pub bg: BgEffects,
    pub count: CountWidget,
    pub prize: PrizeWidget,
    /// Les deux boutons (*No*, *Yes*) et le curseur ; le nombre de poses de sa séquence
    /// (chaque pose relance son animation).
    pub buttons: [Sprite; 2],
    pub pointer: Sprite,
    pub pointer_posed: u32,
    /// Le texte écrit dans la boîte (`None` : effacé).
    pub text: Option<Text>,
    /// Les sons communs demandés à ce tour.
    pub sounds: Vec<u8>,
    /// Le stylet posé à ce tour (pixels de l'écran du bas) et le stylet tenu ; posés par
    /// l'appelant avant [`Stairs::step`].
    pub touch_down: Option<(i32, i32)>,
    pub touch_held: bool,
}

fn fade(start: i32, target: i32) -> Fade {
    Fade {
        active: true,
        value: start,
        time: 0,
        duration: 5,
        start,
        target,
        end: None,
    }
}

impl Stairs {
    /// `StairsScreenInit` : le fondu d'entrée depuis la luminosité `brightness` laissée par
    /// l'écran d'avant (−16 au premier palier, −17 après une scène de fin : mesuré sur les 12
    /// paliers de `surv_ten`), le compteur et le lot posés sur `wins − 1`.
    pub fn new(wins: i32, rewards: &[i32; 11], brightness: i32) -> Self {
        let shown = (wins - 1).max(0);
        let (count, prize) = if wins > 0 {
            (CountWidget::set(shown), PrizeWidget::set(shown, rewards))
        } else {
            (CountWidget::set(0), PrizeWidget::set(0, rewards))
        };
        Self {
            wins,
            rewards: *rewards,
            idle: false,
            busy: 1,
            result: 0,
            state: 0,
            cursor: 0,
            fade: fade(brightness << 12, 0),
            fade_result: None,
            delayed: None,
            bg: BgEffects::default(),
            count,
            prize,
            buttons: [
                Sprite::at(BUTTONS[0].0, BUTTONS[0].1, 0),
                Sprite::at(BUTTONS[1].0, BUTTONS[1].1, 0),
            ],
            pointer: Sprite::at(0, 0, 0),
            pointer_posed: 0,
            text: None,
            sounds: Vec::new(),
            touch_down: None,
            touch_held: false,
        }
    }

    /// `StairsBusyBegin`, `StairsBusyEnd`.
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

    /// `StairsFrameEffectStart` : le cadre s'ouvre (`0x400`) ou se ferme (`0x800`).
    fn frame(&mut self, st: u8) {
        self.bg.open(st, FRAME_LENGTH, FRAME_MASK);
        self.begin();
    }

    /// `StairsButtonsSetLit` et `StairsCursorPlace` : le bouton visé allumé (cellules 1 et 2
    /// pour *No*, 0 et 3 pour *Yes*), le curseur posé dessus, sa séquence relancée.
    fn aim(&mut self) {
        let yes = self.cursor != 0;
        self.buttons[0].cell = i32::from(!yes);
        self.buttons[1].cell = if yes { 3 } else { 2 };
        self.pointer.pos = self.buttons[usize::from(yes)].pos;
        self.pointer_posed += 1;
    }

    /// `StairsButtonsShow`.
    fn show_buttons(&mut self, on: bool) {
        if on {
            self.cursor = 1;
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
        // `StairsFadeStep` : fini, sa tâche se ferme, puis son rappel.
        if crate::ready::fade_step(&mut self.fade) {
            self.end();
            match self.fade_result.take() {
                Some(r) => self.result = r,
                None => {
                    // `StairsFadeOpenDone`.
                    self.frame(bg::OPEN);
                    if self.wins > 0 {
                        self.count.count_up(&mut self.sounds);
                    }
                }
            }
        }
        // `StairsDelayedCallStep`.
        if let Some((what, wait)) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                let what = *what;
                self.delayed = None;
                self.call(what);
                self.end();
            }
        }
        // `StairsSpritesTweensStep` : la pulsation du curseur (finie, sa séquence repart),
        // puis celles des boutons.
        if self.pointer.pulse_step(frames) {
            self.pointer_posed += 1;
        }
        for b in &mut self.buttons {
            b.pulse_step(frames);
        }
        // `StairsBgEffectsStep`.
        self.bg.step(1);
        match self.bg.state(FRAME_MASK) {
            bg::CLOSED => {
                self.end();
                self.frame(bg::OPEN);
            }
            bg::OPENED => {
                self.end();
                self.show_buttons(true);
                self.text = Some(if self.state == 1 {
                    Text::Quit {
                        reward: crate::survive::reward(&self.rewards, self.wins) > 0,
                    }
                } else {
                    Text::Menu {
                        first: self.wins <= 0,
                    }
                });
            }
            _ => {}
        }
        // Le compteur ; son ancien chiffre replié (ou un nouveau déplié), le lot part.
        if matches!(self.count.update(frames), 8 | 9) {
            self.prize.start(&self.rewards, &mut self.sounds);
        }
        self.prize.update(frames, &mut self.sounds);
        // (Le résultat posé, l'écran est fini : la manette n'est plus lue `[CRA][CONFIRMÉ EXP-073 :
        // le son de surv_win, A appuyé au tour de la sortie sans son 7]`.)
        if self.idle && self.result == 0 {
            self.input(pressed);
        }
        (self.touch_down, self.touch_held) = (None, false);
    }

    /// `StairsMenuInput`, `StairsQuitInput` : le stylet sur un bouton le vise et le valide ;
    /// sinon la croix bascule, A valide, B vise *No* et valide.
    fn input(&mut self, pressed: u16) {
        let hit = self.touch_down.and_then(|(x, y)| {
            BUTTONS.iter().position(|&(bx, by)| {
                (bx - TOUCH_HALF.0..bx + TOUCH_HALF.0).contains(&x)
                    && (by - TOUCH_HALF.1..by + TOUCH_HALF.1).contains(&y)
            })
        });
        let refuse = if let Some(k) = hit {
            self.cursor = k as i32;
            self.aim();
            false
        } else if self.touch_held {
            return;
        } else if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            self.cursor ^= 1;
            self.sounds.push(sounds::MOVE);
            self.aim();
            return;
        } else if pressed & keys::A != 0 {
            false
        } else if pressed & keys::B != 0 {
            true
        } else {
            return;
        };
        if refuse {
            self.cursor = 0;
            self.aim();
        }
        self.delayed = Some((
            if self.state == 1 {
                Delayed::Quit
            } else {
                Delayed::Menu
            },
            DELAY,
        ));
        self.begin();
        // Le bouton choisi et le curseur pulsent (`SpriteObjStartEffect(0x80000)`).
        for s in [
            &mut self.buttons[(self.cursor != 0) as usize],
            &mut self.pointer,
        ] {
            s.flags |= SHOWN;
            s.pulse = Some(None);
        }
        self.sounds.push(if self.cursor == 0 {
            sounds::BACK
        } else {
            sounds::OK
        });
    }

    /// `StairsMenuChosen`, `StairsQuitChosen`.
    fn call(&mut self, what: Delayed) {
        if self.cursor == 0 {
            // *No* : l'autre page (le cadre se ferme, puis se rouvre sur son texte).
            self.state = i32::from(what == Delayed::Menu);
            self.frame(bg::CLOSE);
            self.text = None;
            self.show_buttons(false);
        } else {
            let r = if what == Delayed::Menu {
                result::FIGHT
            } else {
                result::RETREAT
            };
            self.fade = fade(0, -0x10000);
            self.fade_result = Some(r);
            self.begin();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REWARDS: [i32; 11] = [
        0, 1000, 2000, 4000, 8000, 16000, 32000, 64000, 128_000, 256_000, 512_000,
    ];

    /// Les tours jusqu'à ce que `until` soit vrai (au plus 200), la touche `key` au premier.
    fn run(s: &mut Stairs, key: u16, until: impl Fn(&Stairs) -> bool) -> i32 {
        for tour in 1..=200 {
            s.step(if tour == 1 { key } else { 0 }, 1);
            if until(s) {
                return tour;
            }
        }
        panic!("jamais atteint");
    }

    #[test]
    fn the_retreat_follows_the_relevé_calendar() {
        // surv_quit (survive.log, images) : premier tour 590 ; menu prêt à 604 ; B à 608, la
        // question prête à 637 ; A à 640, le résultat 2 à 656.
        let mut s = Stairs::new(0, &REWARDS, -16);
        assert_eq!(run(&mut s, 0, |s| s.idle), 604 - 589);
        assert_eq!((s.cursor, s.text), (1, Some(Text::Menu { first: true })));
        assert_eq!(run(&mut s, 0, |_| true) + run(&mut s, 0, |_| true), 2);
        s.step(0, 1);
        // (Tour 608 : B.)
        assert_eq!(run(&mut s, keys::B, |s| s.idle), 637 - 607);
        assert_eq!(
            (s.state, s.cursor, s.text),
            (1, 1, Some(Text::Quit { reward: false }))
        );
        s.step(0, 1);
        s.step(0, 1);
        assert_eq!(run(&mut s, keys::A, |s| s.result != 0), 656 - 639);
        assert_eq!(s.result, result::RETREAT);
        assert_eq!(s.fade.value >> 12, -16);
    }

    #[test]
    fn yes_at_the_menu_goes_to_the_fight() {
        let mut s = Stairs::new(3, &REWARDS, -17);
        run(&mut s, 0, |s| s.idle);
        assert_eq!(s.text, Some(Text::Menu { first: false }));
        run(&mut s, keys::A, |s| s.result != 0);
        assert_eq!(s.result, result::FIGHT);
    }

    #[test]
    fn the_counter_flips_like_the_relevé() {
        // surv_win, le palier d'une victoire : deux tours après le départ du changement,
        // l'ancien chiffre est à 0,977 et le nouveau à 0,032 (matrices relevées : PD = 0x106 et
        // 0x1F44, soit 256 / 0,977 et 256 / 0,032).
        let mut c = CountWidget::set(0);
        let mut sounds = Vec::new();
        assert!(c.count_up(&mut sounds));
        assert_eq!(sounds, [sounds::COUNT]);
        assert_eq!(c.new_digits[2].scale, Some(FOLDED));
        for _ in 0..3 {
            assert_eq!(c.update(1), 1);
        }
        let (old, new) = (
            c.digits[2].scale.expect("ancien"),
            c.new_digits[2].scale.expect("nouveau"),
        );
        assert_eq!(((0x1000 << 8) / old, (0x1000 << 8) / new), (0x106, 0x1F44));
        // Vingt images de volet : l'ancien replié rend 9 et disparaît, le nouveau reste.
        let codes: Vec<i32> = (0..18).map(|_| c.update(1)).collect();
        assert_eq!(codes.iter().filter(|&&c| c == 9).count(), 1);
        assert_eq!(codes.last(), Some(&9));
        assert!(!c.digits[2].shown && c.new_digits[2].shown);
        assert_eq!((c.new_digits[2].value, c.new_digits[2].scale), (1, None));
    }

    #[test]
    fn the_prize_cascades_at_ten_wins() {
        // De 0,00 $ à 10,00 $ : trois chiffres repliés l'un après l'autre, puis quatre dépliés.
        let mut p = PrizeWidget::set(9, &REWARDS);
        assert_eq!(
            p.digits.map(|d| d.shown),
            [false, false, false, false, true, true, true]
        );
        assert_eq!(p.symbol_x, PRIZE_BASE_X + 64 - 8);
        let mut sounds = Vec::new();
        assert!(p.start(&REWARDS, &mut sounds));
        assert_eq!(p.symbol_x, PRIZE_BASE_X + 48 - 8);
        let tours = (1..200)
            .find(|_| p.update(1, &mut sounds) == 4)
            .expect("fin");
        // Chaque volet : six images, son départ au tour où le précédent finit ; un tour de plus
        // au départ, et un au passage du repli au dépli (le premier chiffre montré vient avant
        // le dernier dans la passe).
        assert_eq!(tours, 2 + 7 * PRIZE_FLAP);
        assert_eq!(p.digits.map(|d| d.value), [0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(
            p.digits.map(|d| d.shown),
            [false, false, false, true, true, true, true]
        );
        assert_eq!(sounds.len(), 7);
        // Sans changement de dizaine, rien ne part.
        assert!(!PrizeWidget::set(3, &REWARDS).start(&REWARDS, &mut sounds));
    }
}
