//! L'arbitre du lancement : les phases 0 à 4 d'un vrai combat, du premier tour de l'intro au
//! coup d'envoi (Phase 8, sous-étape 5, palier 6). Référence :
//! `docs/experiments/EXP-034-lancement-depuis-le-cube.md`, « Palier 6 ».
//!
//! Image : un chef d'orchestre qui joue la même partition à chaque tour de boucle : d'abord
//! les caméras, puis le canon et les dés, puis chaque Robo, et enfin il regarde s'il faut
//! passer au mouvement suivant. Seul le contenu change d'une phase à l'autre :
//! - **phase 0, l'intro** : la caméra suit son trajet ; un minuteur descend ; tenir A, ou la
//!   fin du minuteur, ou le canon déjà prêt, ouvre la phase 1 ;
//! - **phase 1, le canon** : chaque Robo voyage collé à son dé ; au tir, phase 3 ;
//! - **phases 3 et 4, les dés** : chaque Robo au fond de son dé ; à l'ouverture, il joue
//!   l'animation de la face (martèlement compris ; un coup reçu le fait sortir aussitôt) ;
//!   sorti, il se bat déjà (l'appelant le fait avancer, [`Fighters`]) ; les deux dehors :
//!   phase 5, le lacet des caméras reçoit sa vitesse.
//!
//! Il ne connaît ni les fichiers ni l'écran : il reçoit les manettes, le générateur et
//! l'arène, et tient le canon ([`Launcher`]), les deux Robos ([`Rider`]) et les deux
//! caméras ([`Camera`]). Le compteur de boucle est celui de l'appelant (0 au premier tour de
//! l'intro, EXP-034 relevé 8).

use crate::sound::{Music, SoundRequest};
use hadron_fx::{Fx32, Matrix33, Vec3};

use crate::camera::{Camera, CameraParams, IntroPath, Subject};
use crate::collision::CollisionWorld;
use crate::launch::{CANNON_TURNS, Launcher, Stage};
use crate::pose::{BodyRig, Clip};
use crate::rider::{DICE_FIRST_SLOT, DiceBody, Rider};
use crate::{Buttons, Rand};

/// Le minuteur de l'intro au premier tour (`[combat + 0x38]`) : 120,0 ; −1,0 par tour, la
/// phase 0 s'arrête quand il atteint 0. `[CRA][code lu]` : le jeu y range la longueur en
/// images de l'animation de l'intro de l'arène, décalée de 12 (`0x020E5CAC`, `0x020E2740`) ;
/// les 39 animations `_BEG` de la ROM font 120 images (`hadron animation`), d'où cette
/// constante.
pub const INTRO_TIMER: Fx32 = Fx32::from_int(120);

/// Les boutons qui abrègent l'intro : ceux liés à la touche du jeu n° 1 (`0x0203E8C0(config,
/// 1)`), soit A dans la configuration de touches 0 `[CRA][CONFIRMÉ EXP-034]` (relevé 10,
/// scène `a_intro`). Les configurations 1 à 3 (X, R ou Y) ne sont pas gérées.
pub const SKIP_INTRO: Buttons = Buttons::A;

/// La phase de l'arbitre (`monde + 0x945C`), pendant le lancement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 0 : l'intro (`0x020E8C60`).
    Intro,
    /// 1 : le canon, jusqu'au tir (`0x020E8A0C`).
    Cannon,
    /// 3 : les dés volent, puis se posent (`0x020E8588`).
    Dice,
    /// 4 : au moins un dé est ouvert (même gestionnaire).
    Opening,
    /// 5 : le combat ; l'arbitre du lancement a fini (la suite : [`crate::bout`]).
    Fight,
}

impl Phase {
    /// Le numéro rangé par le jeu.
    pub const fn code(self) -> i32 {
        match self {
            Phase::Intro => 0,
            Phase::Cannon => 1,
            Phase::Dice => 3,
            Phase::Opening => 4,
            Phase::Fight => 5,
        }
    }
}

/// Le plan de chaque caméra, tel que le gestionnaire l'écrit dans le tableau des modes pour le
/// tour suivant (le mode passé à `UpdateCamera`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    /// Mode 1 : le trajet de l'intro ([`Camera::intro`]).
    Intro,
    /// Mode 2 : le canon et le vol ([`Camera::cannon`]).
    Cannon,
    /// Mode 3 : les deux dés posés ([`Camera::frame_both`]).
    Dice,
    /// Mode 7 : le dé ouvert de ce joueur ([`Camera::frame_own`]).
    Own,
    /// Mode 4 : la vue habituelle du combat ([`Camera::step`]).
    Fight,
}

impl Shot {
    /// Le numéro du mode d'`UpdateCamera`.
    pub const fn code(self) -> u8 {
        match self {
            Shot::Intro => 1,
            Shot::Cannon => 2,
            Shot::Dice => 3,
            Shot::Own => 7,
            Shot::Fight => 4,
        }
    }
}

/// Le grand texte que l'arbitre demande au HUD pendant ce tour (la valeur rendue par le
/// gestionnaire de la phase 0, `0x020E8C60` ; `CombatMain` appelle alors `HudStartAnim`)
/// `[CRA][code lu, CONFIRMÉ EXP-042]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announce {
    /// Rendu 1 → `HudStartAnim(0)` : « READY » glisse. Quand l'horloge du trajet de l'intro
    /// vaut exactement sa fin − 30,0 (le 90ᵉ tour à `stage001`).
    Ready,
    /// Rendu 2 → `HudStartAnim(2)` : le compte « 3, 2, 1, LAUNCH! ». Au tour du passage à la
    /// phase 1 (prioritaire sur [`Announce::Ready`]).
    Countdown,
}

/// À combien d'images de la fin du trajet de l'intro « READY » est lancé (`0x1E000`).
const READY_BEFORE_END: Fx32 = Fx32::from_int(30);

/// Ce qu'il faut savoir du corps d'un Robo pour son passage dans le dé.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub rig: &'a BodyRig,
    /// Les animations du corps, une par case de sa table (`DICE_*` en cases 37 à 42).
    pub clips: &'a [Option<Clip>],
    /// L'échelle du corps (`[body + 0x244]`).
    pub scale: i32,
    /// `[body + 0x184]`, recopié moins 1 dans `S + 0x28` (rôle `[INCONNU]`).
    pub marker: i16,
}

/// Ce que l'arbitre lit sans le changer.
#[derive(Clone, Copy, Debug)]
pub struct Setting<'a> {
    /// L'arène, pour le vol des dés.
    pub world: Option<&'a CollisionWorld>,
    /// Le trajet de la caméra de l'intro (`stageNNN_BEG`).
    pub intro: &'a IntroPath,
    /// Les réglages des deux caméras (les mêmes pendant tout le lancement).
    pub camera: CameraParams,
    /// Le corps de chaque Robo.
    pub bodies: [Body<'a>; 2],
}

/// Un instant d'un tour où l'appelant peut regarder ([`Kickoff::tick_watched`]) : ce sont les
/// instants que photographient nos relevés.
#[derive(Clone, Copy, Debug)]
pub enum Moment<'a> {
    /// Les deux caméras, juste après leur pas (sortie d'`UpdateCamera`).
    Cameras(&'a [Camera; 2]),
    /// Le gestionnaire des dés, entre sa partie « canon » et la mise à jour des dés (entrée
    /// de `0x020F03DC`).
    Dice(&'a Launcher),
    /// Les deux Robos à l'entrée du pas du combat (`0x020E9638`, phases 3 et 4).
    Step(&'a [Rider; 2]),
    /// Le gestionnaire juste après son rafraîchissement (`0x020EE4C4`) : le canon, les dés et
    /// les effets tels qu'ils sont dessinés, avant que l'arbitre ne touche au canon (EXP-053).
    Shown(&'a Launcher),
}

/// Ce que l'appelant fait pendant le pas du combat (`0x020E9638`, phases 3 et 4), Robo par
/// Robo, dans l'ordre du jeu (Robo 1, puis Robo 2) : un coup déposé par le pistolet du Robo 1
/// est donc lu par le Robo 2 dans **le même** pas `[CRA][CONFIRMÉ EXP-034]` (relevé 11).
pub trait Fighters {
    /// Le générateur aléatoire (le vol des dés y tire).
    fn rand(&mut self) -> &mut Rand;
    /// Ce que lit le Robo `i` dans son dé ouvert : les boutons qu'il tient (`u16 S + 0x3AC0`,
    /// le martèlement) et la case « coup reçu » de sa boîte aux lettres (`s16 S + 0x376` : le
    /// genre du dernier coup, 0 = boîte vide). Un coup reçu le fait sortir aussitôt ; ses PV
    /// et sa réaction viennent à son premier pas de combat (sa boîte reste pleine jusque-là).
    fn in_die(&mut self, i: usize, riders: &[Rider; 2]) -> (u16, i16);
    /// Le Robo `i`, sorti de son dé, fait son pas de combat (`UpdateRobo`, puis ses armes) ;
    /// `riders` : les deux Robos tels que l'arbitre les tient (un Robo tout juste sorti y
    /// est encore dans l'état de sa sortie) ; `cameras` : les deux caméras de ce tour (leur
    /// angle oriente la croix). Rend la place du Robo `i` après son pas : les caméras la
    /// cadrent.
    fn fight(&mut self, i: usize, riders: &[Rider; 2], cameras: &[Camera; 2]) -> Vec3;
    /// Le passage à la phase 5, avant le pas du combat de ce tour : `PhaseCubes` y active la
    /// Fusion pure de notre Robo si sa jauge est automatique (`SoulIsAutomatic`, puis
    /// `SoulActivate(…, 1)`) `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, cmd118]`.
    fn fight_starts(&mut self) {}
}

/// Ce que l'arbitre a dessiné pour un Robo pendant le dernier tour (phases 3 et 4), avant le
/// pas du combat (EXP-053) : l'état du Robo **à ce moment-là** (le dé peut s'ouvrir juste
/// après, le Robo bouger dans son pas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DieDraw {
    /// Rien (avant les dés, ou Robo sorti, ou dé ouvert au bout de son animation).
    Nothing,
    /// L'ombre de son dé fermé (`DrawShadowVolume`, `0x020E870C`), à la place du dé, tournée
    /// comme le Robo (`S + 0x104`) avant que son dé ne s'ouvre.
    Shadow { rotation: Matrix33 },
    /// Son dé ouvert (`CubeOpenClock`, `0x020E87F4`), au centre du Robo (`S + 0x308`), sa
    /// hauteur (`S + 0x74`) servant de plancher.
    Open { center: Vec3, floor: Fx32 },
}

/// L'état de l'arbitre d'un tour à l'autre.
#[derive(Clone, Debug, PartialEq)]
pub struct Kickoff {
    pub phase: Phase,
    /// Le minuteur de l'intro (`[combat + 0x38]`).
    pub timer: Fx32,
    /// Le tableau des modes de caméra, un par joueur, écrit pour le tour suivant.
    pub shots: [Shot; 2],
    /// La durée du canon donnée au gestionnaire des dés (75, ou 70 selon un réglage de la
    /// boucle `[INCONNU]`).
    pub cannon_turns: u16,
    pub launcher: Launcher,
    /// Les deux Robos. Un Robo sorti de son dé (`aboard` = 3) se bat : c'est l'appelant qui
    /// le fait avancer ([`Fighters::fight`]) ; seule sa place est gardée ici, pour les
    /// caméras.
    pub riders: [Rider; 2],
    /// La caméra de chaque joueur (`monde + 0x9258`, `+0x92F0`).
    pub cameras: [Camera; 2],
    /// La hauteur visée de chaque Robo (`[Robo + 0x324]`), pour le cadrage.
    pub heights: [Fx32; 2],
    /// Le grand texte demandé au HUD pendant le dernier tour (`None` : aucun).
    pub announce: Option<Announce>,
    /// « YOU> » : allumé (`H + 0x88`), au-dessus de ce point du monde (la place de notre Robo,
    /// le joueur 1, sur son dé), que le HUD projette à l'écran (`H + 0x8C`, `+0x8E`). Allumé
    /// par la phase 1 quand le canon vise (état 3 ou plus), éteint au tir (`0x020E8B50` à
    /// `0x020E8BE0`) `[CRA][code lu, CONFIRMÉ EXP-042]`.
    pub you: Option<Vec3>,
    /// Ce que l'arbitre a dessiné pour chaque Robo pendant le dernier tour.
    pub die_draws: [DieDraw; 2],
    /// L'horloge de la pose de chaque Robo dans son dé ouvert pendant le dernier tour : celle
    /// de la fin du pas d'avant (le pas pose le Robo, puis avance l'horloge), celle de son
    /// dessin (EXP-053).
    pub pose_clocks: [i32; 2],
    /// Les sons demandés par le lancement pendant le dernier tour, dans l'ordre du jeu : le
    /// canon, les dés, les dés qui s'ouvrent, les Robos qui en sortent (EXP-057) ; pas ceux du
    /// combat des Robos sortis ([`Fighters::fight`]).
    pub sounds: Vec<SoundRequest>,
    /// Combien de ces sons viennent avant ceux du combat du premier Robo sorti ; `None` :
    /// aucun Robo sorti à ce tour.
    pub fight_sounds_at: Option<usize>,
    /// Le premier tour est joué (`SEQ_BATTLESTART` demandée).
    pub started: bool,
}

/// Un Robo dans son dé fermé, dans son dé ouvert, sorti (`S + 2`).
const CLOSED: i8 = 1;
const OPEN: i8 = 2;
const OUT: i8 = 3;

impl Kickoff {
    /// L'arbitre au premier tour de l'intro : phase 0, minuteur plein, caméras en mode 1.
    pub fn new(
        launcher: Launcher,
        riders: [Rider; 2],
        cameras: [Camera; 2],
        heights: [Fx32; 2],
    ) -> Self {
        Self {
            phase: Phase::Intro,
            timer: INTRO_TIMER,
            shots: [Shot::Intro; 2],
            cannon_turns: CANNON_TURNS,
            launcher,
            riders,
            cameras,
            heights,
            announce: None,
            you: None,
            die_draws: [DieDraw::Nothing; 2],
            pose_clocks: [0; 2],
            sounds: Vec::new(),
            fight_sounds_at: None,
            started: false,
        }
    }

    /// Un tour de boucle. `held` : les boutons tenus de chaque joueur (la manette, pour
    /// abréger l'intro) ; `touches` : les touches du jeu données au canon (les mêmes en
    /// configuration 0) ; `fighters` : le générateur, et le pas du combat de chaque Robo
    /// ([`Fighters`]). Après le tour qui passe à la phase 5 ([`Phase::Fight`]), l'arbitre ne
    /// fait plus rien : la suite est à [`crate::bout`].
    pub fn tick(
        &mut self,
        setting: &Setting,
        held: [Buttons; 2],
        touches: [Buttons; 2],
        fighters: &mut dyn Fighters,
    ) {
        self.tick_watched(setting, held, touches, fighters, &mut |_| {});
    }

    /// Comme [`Kickoff::tick`], avec un observateur appelé aux instants de [`Moment`] (les
    /// tests y comparent l'arbitre aux relevés).
    pub fn tick_watched(
        &mut self,
        setting: &Setting,
        held: [Buttons; 2],
        touches: [Buttons; 2],
        fighters: &mut dyn Fighters,
        watch: &mut dyn FnMut(Moment),
    ) {
        self.announce = None;
        self.die_draws = [DieDraw::Nothing; 2];
        self.sounds.clear();
        self.fight_sounds_at = None;
        // La musique du départ : le jeu la lance juste avant la boucle du combat, c'est-à-dire
        // avant le premier tour (`0x020E63BC`) ; ici, en tête du premier.
        if !self.started {
            self.started = true;
            self.sounds.push(SoundRequest::Music(Music::BattleStart));
        }
        match self.phase {
            Phase::Intro => self.intro(setting, held, touches, fighters.rand(), watch),
            Phase::Cannon => self.cannon(setting, touches, fighters.rand(), watch),
            Phase::Dice | Phase::Opening => self.dice(setting, touches, fighters, watch),
            Phase::Fight => {}
        }
    }

    /// Le gestionnaire des dés (`0x020EE770`) puis son rafraîchissement (`0x020EE4C4`), comme
    /// [`Launcher::update`] et [`Launcher::refresh`], avec l'observateur entre le canon et les
    /// dés.
    fn launch(
        &mut self,
        setting: &Setting,
        touches: [Buttons; 2],
        rand: &mut Rand,
        watch: &mut dyn FnMut(Moment),
    ) {
        self.launcher.manage(touches, &mut self.sounds);
        watch(Moment::Dice(&self.launcher));
        self.launcher
            .step_dice(setting.world, rand, &mut self.sounds);
        self.launcher.refresh();
        watch(Moment::Shown(&self.launcher));
    }

    /// Un tour de la phase 0 (`0x020E8C60`).
    fn intro(
        &mut self,
        setting: &Setting,
        held: [Buttons; 2],
        touches: [Buttons; 2],
        rand: &mut Rand,
        watch: &mut dyn FnMut(Moment),
    ) {
        self.film(setting, watch);
        self.timer -= Fx32::ONE;
        self.shots = [Shot::Intro; 2];
        self.launch(setting, touches, rand, watch);
        // « READY » quand l'animation de l'intro arrive à 30 images de sa fin. Le jeu lit
        // l'horloge de l'animation de l'arène (`[[monde + 0x7598 + 0x1DC] + 0]`) ; ici celle du
        // trajet de la caméra, qui joue la même animation `[CRA][vérifiée EXP-042]` (même tour à
        // `stage001`).
        if self.cameras[0].clock == setting.intro.end() - READY_BEFORE_END {
            self.announce = Some(Announce::Ready);
        }
        let skipped = held.iter().any(|h| h.bits() & SKIP_INTRO.bits() != 0);
        if self.launcher.stage == Stage::Free || skipped || self.timer.raw() <= 0 {
            self.phase = Phase::Cannon;
            self.shots = [Shot::Cannon; 2];
            self.announce = Some(Announce::Countdown);
        }
    }

    /// Un tour de la phase 1 (`0x020E8A0C`).
    fn cannon(
        &mut self,
        setting: &Setting,
        touches: [Buttons; 2],
        rand: &mut Rand,
        watch: &mut dyn FnMut(Moment),
    ) {
        self.film(setting, watch);
        // Chaque Robo est posé sur son dé **avant** la mise à jour des dés.
        for (rider, die) in self.riders.iter_mut().zip(&self.launcher.dice) {
            rider.follow(die);
        }
        self.launch(setting, touches, rand, watch);
        // « YOU> » : allumé tant que le canon vise, au-dessus de notre Robo posé sur son dé (sa
        // place gardée si elle est nulle) ; éteint au tir.
        let ours = self.riders[0].position;
        if self.launcher.stage.code() >= Stage::Free.code() && ours != Vec3::ZERO {
            self.you = Some(ours);
        }
        if self.launcher.stage == Stage::Fired {
            self.you = None;
        }
        match self.launcher.stage {
            Stage::Fired => {
                // La musique de l'arène, au tour du tir (`0x020E8BD8`).
                self.sounds.push(SoundRequest::Music(Music::Arena));
                self.phase = Phase::Dice;
                for rider in &mut self.riders {
                    rider.board();
                }
            }
            Stage::Free => self.launcher.start_cannon(self.cannon_turns),
            _ => {}
        }
    }

    /// Un tour des phases 3 et 4 (`0x020E8588`).
    fn dice(
        &mut self,
        setting: &Setting,
        touches: [Buttons; 2],
        fighters: &mut dyn Fighters,
        watch: &mut dyn FnMut(Moment),
    ) {
        self.film(setting, watch);
        self.launch(setting, touches, fighters.rand(), watch);
        // Chaque Robo : au fond de son dé, ou le dé s'ouvre (phase 4) ; puis le plan de sa
        // caméra pour le tour suivant.
        for i in 0..2 {
            let rider = &mut self.riders[i];
            // Dans son dé ouvert depuis un tour au moins : le dé s'ouvre (`CubeOpenClock`) ;
            // au tour où il s'ouvre, l'arbitre passe par l'autre branche (EXP-053).
            let was = rider.aboard;
            let before = (rider.rotation, rider.center, rider.position.y);
            if rider.in_die(&self.launcher.dice[i], setting.bodies[i].marker) {
                self.phase = Phase::Opening;
            }
            self.die_draws[i] = match was {
                CLOSED => DieDraw::Shadow { rotation: before.0 },
                OPEN if self.launcher.dice[i].open(i, &mut self.sounds) => DieDraw::Open {
                    center: before.1,
                    floor: before.2,
                },
                _ => DieDraw::Nothing,
            };
            self.shots[i] = match rider.aboard {
                CLOSED => Shot::Dice,
                OPEN => Shot::Own,
                OUT => Shot::Fight,
                _ => self.shots[i],
            };
        }
        // Les deux dehors : le combat commence (après le pas de caméra de ce tour).
        if self.riders.iter().all(|r| r.aboard == OUT) {
            self.phase = Phase::Fight;
            for camera in &mut self.cameras {
                camera.start_fight();
            }
            fighters.fight_starts();
        }
        // Le pas du combat (`0x020E9638`), Robo 1 puis Robo 2 : dans le dé ouvert,
        // l'animation de la face (un coup reçu fait sortir) ; dehors, le combat, mené par
        // l'appelant.
        watch(Moment::Step(&self.riders));
        for i in 0..2 {
            match self.riders[i].aboard {
                OPEN => {
                    let (held, hit) = fighters.in_die(i, &self.riders);
                    self.pose_clocks[i] = self.riders[i].clock;
                    let rider = &mut self.riders[i];
                    rider.skip = hit;
                    let body = &setting.bodies[i];
                    let slot = (DICE_FIRST_SLOT + rider.dice_animation) as usize;
                    if let Some(Some(clip)) = body.clips.get(slot) {
                        rider.step(
                            held,
                            DiceBody {
                                rig: body.rig,
                                clip,
                                scale: body.scale,
                            },
                            i,
                            &mut self.sounds,
                        );
                    }
                }
                OUT => {
                    self.fight_sounds_at.get_or_insert(self.sounds.len());
                    let place = fighters.fight(i, &self.riders, &self.cameras);
                    self.riders[i].position = place;
                }
                _ => {}
            }
        }
    }

    /// Le pas des deux caméras (`UpdateCameras`, en tête de chaque gestionnaire), chacune
    /// avec le mode écrit au tour d'avant. La caméra d'un joueur a son Robo pour A, l'autre
    /// pour B.
    fn film(&mut self, setting: &Setting, watch: &mut dyn FnMut(Moment)) {
        let subjects: [Subject; 2] = std::array::from_fn(|i| Subject {
            position: self.riders[i].position,
            height: self.heights[i],
        });
        let base = Vec3::from_raw(self.launcher.base);
        for i in 0..2 {
            let (own, other) = (subjects[i], subjects[1 - i]);
            let camera = &mut self.cameras[i];
            let params = &setting.camera;
            match self.shots[i] {
                Shot::Intro => camera.intro(params, setting.intro),
                Shot::Cannon => camera.cannon(params, setting.intro, base),
                Shot::Dice => camera.frame_both(params, own, other),
                Shot::Own => camera.frame_own(params, own),
                Shot::Fight => camera.step(params, own, other),
            }
        }
        watch(Moment::Cameras(&self.cameras));
    }
}
