//! La fin du combat : le KO, le ralenti, le fondu et le verdict (EXP-023).
//! Référence : `docs/experiments/EXP-023-fin-du-combat.md`.
//!
//! Image : un arbitre avec un carnet de trois pages, « combat », « KO », « terminé ». À
//! chaque tour de la boucle du combat, il regarde sa page et dit quoi faire : un pas
//! normal, un pas sans manettes (le ralenti), ou seulement afficher.
//!
//! En vrai, la boucle du combat (`0x020E5CAC`, ov2) aiguille chaque tour sur la phase
//! `[combat + 0x34]` (`0x020E682C`) :
//! - phase 5, le combat : caméras, pas, puis le **guetteur** (`0x020E6960`) : au garage
//!   (drapeau « pas de KO » `[combat + 0x24]`), un Robo à 0 PV ou moins reçoit ses PV max ;
//!   ailleurs, la phase passe à 6 ;
//! - phase 6, le KO (`0x020E828C`) : un tour sur deux fait un pas **avec des manettes
//!   vides**, l'autre ne fait qu'afficher (selon la parité du compteur de tours de la
//!   boucle) ; au-delà de 80 tours, l'écran blanchit, puis l'arbitre compare les PV.
//!
//! Chaque tour finit par la poussée entre Robos (`PushRobos`), même sans pas.

use hadron_fx::Fx32;

use crate::react::Rules;
use crate::soul::{Soul, SoulState};

/// Tours de KO avant le fondu (`0x020E83BC` : le compteur doit dépasser `0x50`).
pub const KO_WAIT: i32 = 0x50;

/// Tours de « TIME UP » avant le fondu (`PhaseTimeUp`, `0x020E7F34` : le compteur doit
/// dépasser `0x2D`) `[CRA][code lu ; CONFIRMÉ EXP-073 : mis_time_up]`.
pub const TIME_UP_WAIT: i32 = 0x2D;

/// Un fondu de l'écran (`[combat + 0x0C]` valeur, `+0x10` pas, `+0x14` cible ; avancé
/// par `0x020EC210`) `[CRA][CONFIRMÉ EXP-023]`. La valeur est une luminosité de la DS :
/// 16,0 = blanc complet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fade {
    pub value: Fx32,
    pub rate: Fx32,
    pub target: Fx32,
    /// Les écrans dont il règle la luminosité (`fondu + 0x18`) : bit 0 l'écran du haut
    /// (`SetBrightnessA`), bit 1 celui du bas (`SetBrightnessB`) `[CRA][code lu]`.
    pub screens: u8,
}

impl Fade {
    /// Pendant le combat (relevés 1 à 4) : valeur 0, pas 1,0, cible 0 : rien ne bouge.
    pub const IDLE: Fade = Fade {
        value: Fx32::ZERO,
        rate: Fx32::ONE,
        target: Fx32::ZERO,
        screens: 3,
    };

    /// Au début de la scène de la Fusion pure (`0x020EC0FC`) : de 0 au noir complet (−16,0)
    /// par pas de −0,5 : 8 tours `[CRA][CONFIRMÉ EXP-032]` (relevé 5).
    pub const SCENE_DARK: Fade = Fade {
        value: Fx32::ZERO,
        rate: Fx32::from_raw(-0x2000),
        target: Fx32::from_raw(-0x10000),
        // L'écran du haut seul : la luminosité du bas (et sa copie en attente) reste à 0
        // `[CRA][CONFIRMÉ EXP-051, relevé 2]`.
        screens: 1,
    };

    /// À la fin de la scène (`0x020EC1B4(…, 0x1000, 1)`) : du noir à 0 par pas de 0,25,
    /// 16 tours de combat `[CRA][CONFIRMÉ EXP-032]` (relevé 5) ; l'écran du haut seul (masque
    /// 1, écrit en dur) `[CRA][code lu ; CONFIRMÉ EXP-051]`.
    pub const SCENE_BACK: Fade = Fade {
        value: Fx32::from_raw(-0x10000),
        rate: Fx32::from_raw(0x1000),
        target: Fx32::ZERO,
        screens: 1,
    };

    /// Au début du vrai combat (`0x020EC1B4(…, 0x1000, 3)`, `0x020E2844`) : le même fondu que
    /// [`Fade::SCENE_BACK`], sur les deux écrans `[CRA][CONFIRMÉ EXP-044]`.
    pub const FIGHT_START: Fade = Fade {
        screens: 3,
        ..Fade::SCENE_BACK
    };

    /// Le départ par le menu de pause (`FusionFadeStart(…, 0x1000, 3)`, `PhasePause`) : de 0
    /// au noir complet par pas de −1,0, 16 tours, les deux écrans `[CRA][code lu ; CONFIRMÉ
    /// EXP-064]` (16 tours en phase 9 dans `launch_film_stage001_ai_pause.log`).
    pub const LEAVE: Fade = Fade {
        value: Fx32::ZERO,
        rate: Fx32::from_raw(-0x1000),
        target: Fx32::from_raw(-0x10000),
        screens: 3,
    };

    /// Préparé au KO (`0x020EC15C`, relevé 3) : de 0 au blanc complet (16,0) par pas de 0,5.
    pub const WHITE_OUT: Fade = Fade {
        value: Fx32::ZERO,
        rate: Fx32::from_raw(0x800),
        target: Fx32::from_raw(0x10000),
        // Le masque vient d'une variable de la boucle du combat (`sp + 0xD0` = 3 à
        // `0x020E6424`) : les deux écrans `[CRA][CONFIRMÉ EXP-041]` (le fondu au blanc des deux
        // écrans, vu aux relevés de fin de combat).
        screens: 3,
    };

    /// Un appel de `0x020EC210` : la valeur avance d'un pas ; si elle atteint ou dépasse la
    /// cible (en partant d'en deçà), elle est posée sur la cible et le fondu est fini (`true`).
    ///
    /// Le code compare l'ancienne et la nouvelle valeur à la cible ; un pas négatif (fondu
    /// qui descend) échange les deux. Seul le cas montant a été relevé.
    pub fn advance(&mut self) -> bool {
        let old = self.value;
        let new = old + self.rate;
        self.value = new;
        let (low, high) = if self.rate < Fx32::ZERO {
            (new, old)
        } else {
            (old, new)
        };
        if low > self.target || self.target > high {
            return false;
        }
        self.value = self.target;
        true
    }
}

/// Le verdict (`[r7 + 0xC4]`, `0x020E83EC`) : du point de vue du joueur d'indice 0 (nous).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Code 2 : nos PV sont plus grands (relevé 3 : 1 000 contre 0).
    Win,
    /// Code 4 : les siens sont plus grands.
    Loss,
    /// Code 5 : autant de PV `[CRA]` (code lu, jamais relevé).
    Draw,
}

impl Verdict {
    /// Le code rangé par le jeu.
    pub fn code(self) -> i32 {
        match self {
            Verdict::Win => 2,
            Verdict::Loss => 4,
            Verdict::Draw => 5,
        }
    }
}

/// La page du carnet de l'arbitre (`[combat + 0x34]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Phase 5 : le combat.
    Fight,
    /// Phase 6 : le KO ; `ticks` = `[combat + 0x2C]`, les tours passés depuis.
    Ko { ticks: i32 },
    /// Phase 7 : le temps écoulé (« TIME UP », hors du mode 6) ; `ticks` : le même compteur.
    TimeUp { ticks: i32 },
    /// La scène de la Fusion pure du Robo d'indice `robo` (phase 16 pour nous) : le combat
    /// est gelé, aucun pas (EXP-032).
    Scene { robo: usize },
    /// Le verdict est rendu : la boucle du combat s'arrête (le jeu change de scène).
    Over(Verdict),
    /// Phase `0x12` : le menu de pause de notre joueur (`PhasePause`) ; il ramène au combat
    /// (le jeu range la phase en `Bout + 0x30`, toujours 5 ici) `[CRA][CONFIRMÉ EXP-064]`.
    Pause,
    /// Phases 9 à `0xF` quittées par le menu : le fondu au noir avant de partir
    /// (`PhaseHandlerDrawOnly`) ; `result` = le résultat rangé à sa fin (`Match + 0xC4` :
    /// 8 pour Quit) `[CRA][code lu ; CONFIRMÉ EXP-064]`.
    Leaving { result: i32 },
    /// Le combat est quitté sans verdict : la boucle s'arrête.
    Left { result: i32 },
}

/// Ce qu'un tour de boucle doit faire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Un pas avec les manettes, puis le guetteur.
    Fight,
    /// Le ralenti, tour pair : un pas avec des manettes vides.
    KoStep,
    /// Le ralenti, tour impair : affichage seul (les PV négatifs y sont ramenés à 0).
    KoDisplay,
    /// Le temps écoulé : un pas avec des manettes vides à chaque tour (`PhaseTimeUp`).
    TimeUpStep,
    /// La scène de la Fusion pure : un tour de scène ([`Bout::scene_turn`]), aucun pas. La
    /// boucle tourne pourtant : la manette est lue et l'IA tire dans le générateur
    /// `[CRA][CONFIRMÉ EXP-032]` (relevé 5).
    Scene,
    /// Le menu de pause : l'esprit de l'adversaire pense, le menu lit les touches ; ni pas,
    /// ni caméra, ni poussée (`PhasePause`) `[CRA][code lu ; CONFIRMÉ EXP-064]`.
    Pause,
    /// Le départ par le menu : la caméra, le fondu, la poussée (`PhaseHandlerDrawOnly`).
    Leaving,
    /// Plus rien : le combat est fini.
    Over,
}

/// Ce qu'a fait un tour de scène ([`Bout::scene_turn`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneTurn {
    /// Le fondu au noir n'est pas fini : la caméra du combat fait encore son pas (7 tours)
    /// `[CRA][CONFIRMÉ EXP-032]` (relevé 6 : notre caméra en mode 4, puis celle de la scène,
    /// mode 8, dès le tour où le fondu finit).
    Fading,
    /// Une étape de la chronologie.
    Playing,
    /// La dernière : le combat reprend au tour suivant.
    Ended,
}

/// Le dernier tour de la chronologie de la scène : au-delà, elle finit (`0x020E585C`).
pub const SCENE_LAST_TURN: i32 = 0x2D;

/// L'arbitre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bout {
    pub phase: Phase,
    /// Le drapeau « pas de KO » (`[combat + 0x24]`) : levé au garage (relevé 1).
    pub no_ko: bool,
    pub fade: Fade,
    /// Le compteur de tours de la boucle (`[sp + 0x124]` de `0x020E5CAC`, +1 à la fin de
    /// chaque tour, `0x020E7200`) : sa parité règle le ralenti.
    pub loop_ticks: u32,
}

impl Bout {
    /// Un combat en phase 5. `loop_ticks` : les tours déjà faits depuis l'entrée dans la
    /// scène du combat (le jeu compte aussi ceux d'avant les pas, l'arrivée dans l'arène).
    pub fn new(no_ko: bool, loop_ticks: u32) -> Self {
        Self {
            phase: Phase::Fight,
            no_ko,
            fade: Fade::IDLE,
            loop_ticks,
        }
    }

    /// Ce que l'arbitre impose aux coups reçus pendant ce tour : pendant le KO (et après),
    /// plus de dégâts.
    pub fn rules(&self) -> Rules {
        Rules {
            no_ko: self.no_ko,
            spared: self.phase != Phase::Fight,
        }
    }

    /// Ce que fait le tour qui commence.
    pub fn turn(&self) -> Turn {
        match self.phase {
            Phase::Fight => Turn::Fight,
            // `0x020E8320` : compteur impair → affichage seul (relevé 4 : 90 pas, 91
            // affichage, 92 pas…).
            Phase::Ko { .. } if self.loop_ticks & 1 != 0 => Turn::KoDisplay,
            Phase::Ko { .. } => Turn::KoStep,
            Phase::TimeUp { .. } => Turn::TimeUpStep,
            Phase::Scene { .. } => Turn::Scene,
            Phase::Pause => Turn::Pause,
            Phase::Leaving { .. } => Turn::Leaving,
            Phase::Over(_) | Phase::Left { .. } => Turn::Over,
        }
    }

    /// Après le pas d'un tour de combat (`0x020E6B70..0x020E6D30`) : en phase 5, le premier
    /// Robo (0, puis 1) dont la jauge est activée lance sa scène : fondu au noir, jauge à
    /// l'état 2. Rend l'indice du Robo. Le fondu en cours n'y fait rien (seul le menu de pause
    /// l'attend, `CombatCheckPauseStart`) : la scène de l'adversaire suit la nôtre au tour qui
    /// la termine `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, cmd118, image 21 742]` (EXP-032
    /// l'avait crue retenue par le fondu d'arrivée).
    pub fn try_scene(&mut self, souls: [&mut Soul; 2]) -> Option<usize> {
        if self.phase != Phase::Fight {
            return None;
        }
        let robo = souls.iter().position(|s| s.state == SoulState::Triggered)?;
        let [first, second] = souls;
        let soul = if robo == 0 { first } else { second };
        soul.state = SoulState::Scene;
        self.phase = Phase::Scene { robo };
        self.fade = Fade::SCENE_DARK;
        Some(robo)
    }

    /// Un tour de scène (`0x020E5384`) avec la jauge du Robo qui la joue : le fondu avance ;
    /// tant qu'il n'est pas fini, rien d'autre ; ensuite, une étape de la chronologie (son
    /// compteur `G + 0x18`, +1 par tour) ; au-delà de [`SCENE_LAST_TURN`], la scène finit :
    /// fondu de retour, combat, jauge à l'état 3, compteur à 0 (puis +1 : il reste à 1 pour
    /// la scène suivante).
    /// `[CRA][CONFIRMÉ EXP-032]` (relevé 5 : 54 tours depuis un compteur à 0, 53 depuis 1).
    pub fn scene_turn(&mut self, soul: &mut Soul) -> SceneTurn {
        if !self.fade.advance() {
            return SceneTurn::Fading;
        }
        let ended = soul.scene_turn > SCENE_LAST_TURN;
        if ended {
            self.fade = Fade::SCENE_BACK;
            self.phase = Phase::Fight;
            soul.state = SoulState::Boosted;
            soul.scene_turn = 0;
        }
        soul.scene_turn += 1;
        if ended {
            SceneTurn::Ended
        } else {
            SceneTurn::Playing
        }
    }

    /// Le guetteur, après le pas d'un tour de combat (`0x020E6960`) `[CONFIRMÉ EXP-023]`.
    /// `hp` = les PV des deux Robos, `max_hp` = les PV max (`u16 [[… + 0x9424] + 6]`, 1 000).
    pub fn watch(&mut self, hp: [&mut i32; 2], max_hp: i32) {
        if self.phase != Phase::Fight {
            return;
        }
        if self.no_ko {
            // Au garage : −2 devient 998 (relevé 1).
            for hp in hp {
                if *hp <= 0 {
                    *hp += max_hp;
                }
            }
        } else if *hp[0] <= 0 || *hp[1] <= 0 {
            // Au pas même du coup fatal (relevés 3 et 4).
            self.phase = Phase::Ko { ticks: 0 };
            self.fade = Fade::WHITE_OUT;
        }
    }

    /// La fin d'un tour de KO, après son pas ou son affichage (`0x020E83AC`) : le compteur
    /// avance ; au-delà de [`KO_WAIT`], le fondu avance ; fini, le verdict compare nos PV
    /// (`hp[0]`) aux siens (`hp[1]`).
    pub fn after_ko(&mut self, hp: [i32; 2]) {
        let Phase::Ko { ticks } = &mut self.phase else {
            return;
        };
        *ticks += 1;
        if *ticks <= KO_WAIT || !self.fade.advance() {
            return;
        }
        let verdict = match hp[0].cmp(&hp[1]) {
            std::cmp::Ordering::Equal => Verdict::Draw,
            std::cmp::Ordering::Greater => Verdict::Win,
            std::cmp::Ordering::Less => Verdict::Loss,
        };
        self.phase = Phase::Over(verdict);
    }

    /// La pendule tombée à 0 pendant le combat, hors du mode 6 (`0x020E6A34`) : la phase 7 et
    /// le même fondu préparé qu'au KO (`KoFadePrepare(…, 0x800, 3)`).
    pub fn time_up(&mut self) {
        if self.phase == Phase::Fight {
            self.phase = Phase::TimeUp { ticks: 0 };
            self.fade = Fade::WHITE_OUT;
        }
    }

    /// La fin d'un tour de « TIME UP », après son pas (`PhaseTimeUp`) : le compteur avance ;
    /// au-delà de [`TIME_UP_WAIT`], le fondu avance ; fini, le verdict compare nos PV (`hp[0]`)
    /// aux siens. `always_lost` : une mission (mode 4 du match), où le temps écoulé vaut
    /// toujours défaite (`Match + 0xC4` = 3 écrit après `PhaseTimeUp`) `[CRA][code lu ;
    /// CONFIRMÉ EXP-073 : mis_time_up, 1 000 PV contre 968, MISSION FAILED]`.
    pub fn after_time_up(&mut self, hp: [i32; 2], always_lost: bool) {
        let Phase::TimeUp { ticks } = &mut self.phase else {
            return;
        };
        *ticks += 1;
        if *ticks <= TIME_UP_WAIT || !self.fade.advance() {
            return;
        }
        let verdict = match hp[0].cmp(&hp[1]) {
            _ if always_lost => Verdict::Loss,
            std::cmp::Ordering::Equal => Verdict::Draw,
            std::cmp::Ordering::Greater => Verdict::Win,
            std::cmp::Ordering::Less => Verdict::Loss,
        };
        self.phase = Phase::Over(verdict);
    }

    /// La fin d'un tour de boucle (`0x020E7200`).
    pub fn end_tick(&mut self) {
        self.loop_ticks = self.loop_ticks.wrapping_add(1);
    }
}

/// L'affichage des PV (`0x020E9D80`, dans `0x020E9B48`) ramène des PV négatifs à 0, dans le
/// Robo lui-même `[CONFIRMÉ EXP-023]` (relevé 4 : −24 → 0 au premier tour d'affichage).
pub fn clamp_shown(hp: &mut i32) {
    if *hp < 0 {
        *hp = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une scène jouée jusqu'au bout depuis un compteur de chronologie donné : rend le
    /// nombre de tours sans pas.
    fn scene_turns(counter: i32) -> u32 {
        let mut bout = Bout::new(true, 0);
        let mut ours = Soul {
            state: SoulState::Triggered,
            scene_turn: counter,
            ..Soul::default()
        };
        let mut theirs = Soul::default();
        assert_eq!(bout.try_scene([&mut ours, &mut theirs]), Some(0));
        let (mut turns, mut fading) = (0, 0);
        while bout.turn() == Turn::Scene {
            turns += 1;
            fading += u32::from(bout.scene_turn(&mut ours) == SceneTurn::Fading);
        }
        // Relevé 6 : 7 tours où notre caméra fait encore son pas.
        assert_eq!(fading, 7);
        assert_eq!((ours.state, ours.scene_turn), (SoulState::Boosted, 1));
        assert_eq!(bout.fade, Fade::SCENE_BACK);
        turns
    }

    #[test]
    fn scene_lasts_like_the_game() {
        // Relevé 5 d'EXP-032 : 1ʳᵉ fusion (compteur à 0) 54 tours, 2ᵉ (compteur resté à 1) 53.
        assert_eq!(scene_turns(0), 54);
        assert_eq!(scene_turns(1), 53);
    }

    /// La scène de l'adversaire part pendant le fondu de retour de la nôtre (`cmd118`).
    #[test]
    fn a_scene_does_not_wait_for_the_fade() {
        let mut bout = Bout::new(true, 0);
        bout.fade = Fade::SCENE_BACK;
        let mut ours = Soul {
            state: SoulState::Boosted,
            ..Soul::default()
        };
        let mut theirs = Soul {
            state: SoulState::Triggered,
            ..Soul::default()
        };
        assert_eq!(bout.try_scene([&mut ours, &mut theirs]), Some(1));
        assert_eq!(theirs.state, SoulState::Scene);
    }

    /// Le fondu du KO : 32 appels de 0,5 jusqu'à 16,0 (relevé 3 : `+0x0C` grimpe de `0x800`
    /// par appel, de l'image 4480 à 4540).
    #[test]
    fn the_white_out_takes_32_calls() {
        let mut fade = Fade::WHITE_OUT;
        let calls = (1..=100).find(|_| fade.advance()).expect("fini");
        assert_eq!((calls, fade.value), (32, Fx32::from_raw(0x10000)));
        // Pendant le combat, le fondu au repos reste à 0 et répond « fini ».
        let mut idle = Fade::IDLE;
        assert!(idle.advance());
        assert_eq!(idle.value, Fx32::ZERO);
    }

    /// Au garage, un Robo à 0 PV ou moins reçoit ses PV max (relevé 1 : −2 → 998), et la
    /// phase ne change pas.
    #[test]
    fn the_garage_refills() {
        let mut bout = Bout::new(true, 0);
        let (mut ours, mut theirs) = (1000, -2);
        bout.watch([&mut ours, &mut theirs], 1000);
        assert_eq!((ours, theirs, bout.phase), (1000, 998, Phase::Fight));
    }

    /// Le déroulé du relevé 4 : KO au tour 89 de la boucle (le premier tour du KO porte le
    /// compteur 90 : un pas), puis pas et affichages en alternance ; le verdict tombe au
    /// 112ᵉ tour du KO (compteur 201 : 80 tours d'attente, 32 de fondu).
    #[test]
    fn the_ko_timeline_of_record_4() {
        let mut bout = Bout::new(false, 89);
        let (mut ours, mut theirs) = (1000, -24);
        assert_eq!(bout.turn(), Turn::Fight);
        bout.watch([&mut ours, &mut theirs], 1000);
        assert_eq!(bout.phase, Phase::Ko { ticks: 0 });
        bout.end_tick();
        let mut turns = Vec::new();
        while bout.turn() != Turn::Over {
            let turn = bout.turn();
            if turn == Turn::KoDisplay {
                clamp_shown(&mut theirs);
            }
            turns.push((bout.loop_ticks, turn));
            bout.after_ko([ours, theirs]);
            bout.end_tick();
        }
        assert_eq!(turns.len(), 112);
        assert_eq!(turns[0], (90, Turn::KoStep));
        assert_eq!(turns[1], (91, Turn::KoDisplay));
        assert_eq!(turns[111], (201, Turn::KoDisplay));
        assert_eq!((theirs, bout.phase), (0, Phase::Over(Verdict::Win)));
    }

    /// Le verdict : égalité, défaite.
    /// Le temps écoulé : 45 tours d'attente, puis le fondu (32 tours de 0,5 jusqu'à 16,0), et
    /// le verdict par les PV ; dans une mission, toujours perdu.
    #[test]
    fn time_up_waits_then_judges_by_hp_or_always_loses() {
        for (always_lost, verdict) in [(false, Verdict::Win), (true, Verdict::Loss)] {
            let mut bout = Bout::new(false, 0);
            bout.time_up();
            assert_eq!(bout.phase, Phase::TimeUp { ticks: 0 });
            let mut turns = 0;
            while bout.turn() == Turn::TimeUpStep {
                bout.after_time_up([1000, 968], always_lost);
                turns += 1;
            }
            assert_eq!((turns, bout.phase), (45 + 32, Phase::Over(verdict)));
        }
    }

    #[test]
    fn the_verdict_compares_hp() {
        for (hp, verdict) in [([0, 0], Verdict::Draw), ([0, 500], Verdict::Loss)] {
            let mut bout = Bout::new(false, 0);
            bout.phase = Phase::Ko { ticks: KO_WAIT };
            // Le dernier appel du fondu : 15,5 + 0,5 = 16,0.
            bout.fade = Fade {
                value: Fx32::from_raw(0xF800),
                ..Fade::WHITE_OUT
            };
            bout.after_ko(hp);
            assert_eq!(bout.phase, Phase::Over(verdict));
        }
    }
}
