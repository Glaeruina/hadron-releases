//! Le lancement depuis le dé, partie « canon » (Phase 8, sous-étape 5, palier 2).
//! Référence : `docs/experiments/EXP-034-lancement-depuis-le-cube.md`.
//!
//! Image : avant un vrai combat, chaque Robo est enfermé dans un dé, posé dans un canon.
//! Pendant l'intro, les canons attendent ; puis chaque joueur oriente le sien avec la croix
//! (haut / bas, gauche / droite) pendant 75 tours. A fait tourner le dé plus vite, et un
//! appui sur A dans les tout derniers tours donne un tir plus puissant (trop tôt, la chance
//! est perdue). Au bout du compte : feu.
//!
//! En vrai `[CRA]` (code lu, overlay 2 ; valeurs relevées, EXP-034) : un gestionnaire des dés
//! `M`, mis à jour une fois par tour par l'arbitre (`0x020EE770(M, touches 1, touches 2)`),
//! avec un automate `M + 0x454` :
//! - 0 → 1 au premier tour ;
//! - 1 (intro, `0x020EE3FC`) : décompte `u16 M + 0x44C` de 120 jusqu'au seuil `M + 0x44E` (90),
//!   puis 31 tours d'une animation d'échelle du canon (flottants, affichage seulement) → 2 ;
//! - 2 : le décompte continue ; à 0 → dés en mode 3 (dans le canon), 3 ;
//! - 3 (`0x020EDC94`) : visée libre, sans minuteur ; l'arbitre (phase 1) lance le minuteur
//!   (`0x020ECE20(M, 75)`) → 4 ;
//! - 4 (`0x020ED7EC`) : visée, minuteur `u16 M + 0x44A`, puissance, écrasement ; fin → 5 (tir).
//!
//! A tenu par un joueur pendant les états 0 à 2 saute l'intro (`0x020ECE3C`) → 3.
//!
//! Ce module ne fait que les nombres entiers du canon. Le mouvement des dés (dans le canon,
//! puis en vol) est le palier 3 ; l'échelle du canon pendant l'intro et sa position (`M + 0`
//! à `0x2F`) sont de l'affichage.

use crate::collision::CollisionWorld;
use crate::die::{Die, Surroundings};
pub use crate::launch_effects::{LaunchEffect, LaunchEffects, Puff};
use crate::sound::{RoboSound, SoundRequest, StageSound};
use crate::{Buttons, Rand};
use hadron_fx::geometry::{Command, GeometryEngine};
use hadron_fx::{Angle, Fx32, Vec3};

/// Visée de départ, au milieu (`u16 M + 0x30`, `+0x34`, `+0x50`, `+0x54` au début du combat).
pub const AIM_START: u16 = 8000;
/// Visée maximale (`0x3E80`) ; la minimale est 0.
pub const AIM_MAX: u16 = 16_000;
/// Pas de la visée haut / bas par tour (bas : +, haut : −).
pub const PITCH_STEP: u16 = 1500;
/// Pas de la visée gauche / droite par tour (gauche : +, droite : −).
pub const YAW_STEP: u16 = 1000;
/// Puissance du tir, normale et après un appui sur A au bon moment (`[bloc + 0x18]`).
pub const POWER: i32 = 0x4000;
pub const BOOSTED_POWER: i32 = 0x6000;
/// Écrasement du canon par tour pendant ses 9 derniers tours (`±0xB4` sur l'échelle 1,0).
pub const SQUASH_STEP: i32 = 0xB4;
/// Échelle 1,0.
pub const ONE: i32 = 0x1000;
/// Vitesse de rotation du dé dans le canon (`[dé + 0x30]`, un flottant simple **rangé** tel
/// quel par le canon) : 3,0 sans A, 7,0 avec A tenu.
pub const SPIN_SLOW: f32 = 3.0;
pub const SPIN_FAST: f32 = 7.0;
/// Décompte de l'intro au début du combat, et son seuil (`u16 M + 0x44C`, `+0x44E`).
pub const INTRO_COUNTDOWN: u16 = 120;
pub const INTRO_THRESHOLD: u16 = 90;
/// Durée de l'animation d'échelle du canon, en tours, moins un (`0x1E`).
pub const INTRO_POP_TURNS: u16 = 30;
/// Durée du canon donnée par l'arbitre dans nos relevés (`0x020ECE20(M, 75)` ; 70 pour une
/// autre valeur de l'argument `[sp + 0x54]` de la phase 1, rôle `[INCONNU]`).
pub const CANNON_TURNS: u16 = 75;
/// Mode d'un dé posé dans son canon (`[dé + 0xD8]` = 3, `0x020EF488`).
pub const DIE_IN_CANNON: i32 = 3;

/// Le squelette du canon (`model_lo/effect/cannonbotDS.nsbmdlz`) : la translation de repos
/// des os `msh_arm` et `msh_canon` de chaque côté, **dans l'ordre des joueurs** : joueur 1 =
/// côté droit (`msh_armR`, `msh_canonR`), joueur 2 = côté gauche (`…L`) `[CRA]` (code lu,
/// `0x020ED308`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CannonRig {
    pub arms: [[i32; 3]; 2],
    pub canons: [[i32; 3]; 2],
}

/// Le vecteur du bout du canon, dans le repère de `msh_canon` (`0x0210976C` pour le joueur 1,
/// `0x02109754` pour le joueur 2, données de l'overlay 2).
pub const MUZZLE_OFFSETS: [[i32; 3]; 2] = [[-11776, 21248, -16384], [11776, 21248, -16384]];
/// La base du canon dans `stage001` (`M + 0x00`, (0 ; 14 ; 0) dans les relevés d'EXP-034) :
/// la place par défaut de [`Launcher::base`]. Sa rotation (`u16 M + 0x1A`) vaut 0 et son
/// échelle (`M + 0x20`) 1,0 pendant le canon.
pub const CANNON_BASE: [i32; 3] = [0, 14 * ONE, 0];

/// Longueur des tables de flottants des apparitions du canon (overlay 2).
pub const INTRO_TABLE_LEN: usize = 30;

/// Les tables de flottants des apparitions du canon (EXP-053), lues dans la ROM au lancement
/// (overlay 2, `hadron_assets::load_cannon_intro`) : l'échelle du « pop » (`0x021097E8`), et
/// pour la chute la fraction du chemin (`0x02109860`), l'échelle y (`0x021098D8`) et
/// l'échelle x et z (`0x02109950`). Indice : le minuteur `M + 0x44A` avant son pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntroTables {
    pub pop: [f32; INTRO_TABLE_LEN],
    pub drop_path: [f32; INTRO_TABLE_LEN],
    pub drop_y: [f32; INTRO_TABLE_LEN],
    pub drop_xz: [f32; INTRO_TABLE_LEN],
}

/// La hauteur d'où tombe le canon de l'apparition « chute », au-dessus de sa place de repos
/// (`0x130000` = 304,0, `0x020EE01C`).
pub const DROP_HEIGHT: i32 = 0x13_0000;

/// Ce que l'on voit du canon (EXP-053) : sa place (`M + 0x00`), sa rotation autour de Y
/// (`u16 M + 0x1A`) et son échelle (`M + 0x20`, `+0x24`, `+0x28`). C'est ce que dessine
/// `CubesRefresh` (`0x020EE4C4`) ; la simulation des dés n'en dépend pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CannonShow {
    pub position: Vec3,
    pub rot_y: u16,
    pub scale: [i32; 3],
}

/// L'état de l'automate du gestionnaire des dés (`M + 0x454`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 0 : rien encore.
    Idle,
    /// 1 : intro (décompte jusqu'au seuil, puis apparition du canon).
    Intro,
    /// 2 : fin du décompte.
    Countdown,
    /// 3 : visée libre, en attendant le minuteur de l'arbitre.
    Free,
    /// 4 : le canon, avec son minuteur.
    Cannon,
    /// 5 : le tir (au premier tour, les dés partent), puis le recul (20 tours).
    Fired,
    /// 6 : le canon disparaît (`0x020ED658`).
    Vanishing,
    /// 7 : le canon a disparu ; le gestionnaire ne fait plus que les dés.
    Gone,
    /// 8 : les deux dés sont posés ; le gestionnaire ne fait plus rien.
    Landed,
}

impl Stage {
    /// La valeur rangée par le jeu en `M + 0x454`.
    pub const fn code(self) -> i32 {
        match self {
            Stage::Idle => 0,
            Stage::Intro => 1,
            Stage::Countdown => 2,
            Stage::Free => 3,
            Stage::Cannon => 4,
            Stage::Fired => 5,
            Stage::Vanishing => 6,
            Stage::Gone => 7,
            Stage::Landed => 8,
        }
    }
}

/// Les touches d'un joueur, telles que le gestionnaire des dés les range (`0x020ECDC0`) :
/// tenues (`M + 0x45A + 2 × joueur`), celles du tour d'avant (`+0x45E`), appuyées (`+0x462`)
/// et relâchées (`+0x466`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub held: Buttons,
    pub previous: Buttons,
    pub pressed: Buttons,
    pub released: Buttons,
}

impl Keys {
    /// Une nouvelle lecture : ce qui change entre les deux photos de la manette.
    fn read(&mut self, now: Buttons) {
        let previous = self.held;
        let changed = Buttons::from_bits(now.bits() ^ previous.bits());
        *self = Keys {
            held: now,
            previous,
            pressed: now & changed,
            released: previous & changed,
        };
    }
}

/// Le canon d'un joueur (`M + 0x30` pour le joueur 1, `M + 0x50` pour le 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Barrel {
    /// Visée haut / bas (`u16 + 0`) : bas l'augmente.
    pub pitch: u16,
    /// Visée gauche / droite (`u16 + 4`) : gauche l'augmente.
    pub yaw: u16,
    /// Le recul de la glissière `msh_slide` (`+8`, un flottant simple) : écrit par le tir,
    /// −40 960,0 au premier tour, revenu à 0 en 20 tours ; le dessin en prend la troncature
    /// pour la translation y de l'os (`0x020ED57C`) `[CRA][CONFIRMÉ EXP-053]`.
    pub recoil: f32,
    /// Échelle du canon, qui s'écrase avant le tir (`+0xC`, `+0x10`, `+0x14`, 20.12).
    pub squash: [i32; 3],
    /// Puissance du tir (`+0x18`).
    pub power: i32,
    /// Vrai tant qu'un appui sur A peut encore donner la puissance (`+0x1C`, 1 ou 0).
    pub boost_open: bool,
}

/// Taille de corps au-delà de laquelle le canon est plus gros (`body + 0x248` > 10,0).
pub const BIG_BODY: i32 = 0xA000;

impl Barrel {
    /// Le canon d'un joueur dont le corps a la taille `size` (`body + 0x248`) : plus gros
    /// pour un grand Robo (`0x020EEB50`).
    const fn start(size: Fx32) -> Barrel {
        let squash = if size.raw() > BIG_BODY {
            [0x1666, 0x119A, 0x1666]
        } else {
            [ONE; 3]
        };
        Barrel {
            pitch: AIM_START,
            yaw: AIM_START,
            recoil: 0.0,
            squash,
            power: POWER,
            boost_open: true,
        }
    }

    /// La croix tenue, un tour (`0x020ED7EC` et `0x020EDC94`). Bas l'emporte sur haut, gauche
    /// sur droite. Littéral : l'ajout n'est borné qu'**au tour suivant** (15 500 + 1 500 =
    /// 17 000, puis 16 000), le retrait est borné tout de suite.
    fn aim(&mut self, held: Buttons) {
        if held.contains(Buttons::DOWN) {
            self.pitch = if self.pitch < AIM_MAX {
                self.pitch + PITCH_STEP
            } else {
                AIM_MAX
            };
        } else if held.contains(Buttons::UP) {
            self.pitch = self.pitch.saturating_sub(PITCH_STEP);
        }
        if held.contains(Buttons::LEFT) {
            self.yaw = if self.yaw < AIM_MAX {
                self.yaw + YAW_STEP
            } else {
                AIM_MAX
            };
        } else if held.contains(Buttons::RIGHT) {
            self.yaw = self.yaw.saturating_sub(YAW_STEP);
        }
    }
}

/// Le canon des deux joueurs : l'automate du gestionnaire des dés jusqu'au tir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launcher {
    pub stage: Stage,
    /// Appels du gestionnaire (`u16 M + 0x448`), +1 à chaque tour jusqu'aux dés posés.
    pub calls: u16,
    /// Minuteur (`u16 M + 0x44A`) : apparition du canon, puis le canon.
    pub ticks: u16,
    /// Décompte de l'intro et son seuil (`u16 M + 0x44C`, `+0x44E`).
    pub countdown: u16,
    pub threshold: u16,
    /// Durée du canon (`u16 M + 0x450`), posée par l'arbitre.
    pub duration: u16,
    pub keys: [Keys; 2],
    pub barrels: [Barrel; 2],
    /// Les deux dés (`M + 0x70`, `M + 0x25C`).
    pub dice: [Die; 2],
    /// Le squelette du canon ; `None` : la place de repos des dés n'est pas calculée (elle
    /// est donnée de l'extérieur).
    pub rig: Option<CannonRig>,
    /// La base du canon, sa place de repos dans l'arène (`M + 0x0C`, recopiée en `M + 0x00`) :
    /// [`CANNON_BASE`] par défaut, celle de `stage001` ; ailleurs, voir [`Launcher::with_base`].
    pub base: [i32; 3],
    /// Le type d'apparition du canon (`u8 M + 0x458`) : 0 = « pop », 1 = toupie, 2 = chute
    /// (le jeu le tire au hasard à la création, `0x020EEB3C`) ; voir [`Launcher::with_intro`].
    pub intro_kind: u8,
    /// Les tables des apparitions ; `None` : le « pop » et la chute ne changent pas l'échelle
    /// (seule la fin de l'apparition la met à 1,0).
    pub intro_tables: Option<IntroTables>,
    /// Ce que l'on voit du canon.
    pub show: CannonShow,
    /// Les effets du lancement : fumée du tir, traînée des dés.
    pub effects: LaunchEffects,
}

impl Launcher {
    /// Le gestionnaire au début d'un vrai combat, pour deux corps de tailles `sizes`
    /// (`body + 0x248`) ; relevés 1 et 3 (premier appel). Le décompte de 120 vient d'une
    /// division dont les opérandes ne sont pas encore lus `[INCONNU]` ; le type d'intro
    /// (`M + 0x458`) est **tiré au hasard** entre 0 et 2 (`0x020EEB3C`) : 0 dans nos relevés,
    /// le seul écrit ici.
    pub const fn new(sizes: [Fx32; 2]) -> Self {
        Self {
            stage: Stage::Idle,
            calls: 0,
            ticks: 0,
            countdown: INTRO_COUNTDOWN,
            threshold: INTRO_THRESHOLD,
            duration: 0,
            keys: [Keys {
                held: Buttons::NONE,
                previous: Buttons::NONE,
                pressed: Buttons::NONE,
                released: Buttons::NONE,
            }; 2],
            barrels: [Barrel::start(sizes[0]), Barrel::start(sizes[1])],
            dice: [Die::new(0, sizes[0]), Die::new(1, sizes[1])],
            rig: None,
            base: CANNON_BASE,
            intro_kind: 0,
            intro_tables: None,
            // À la création : à sa place, sans rotation, échelle nulle (`0x020EEB10`).
            show: CannonShow {
                position: Vec3::from_raw(CANNON_BASE),
                rot_y: 0,
                scale: [0; 3],
            },
            effects: LaunchEffects::new(),
        }
    }

    /// Le même gestionnaire, le canon posé en `base` (dans une autre arène que `stage001`) :
    /// les deux dés naissent aussi à cette place `[CRA][CONFIRMÉ EXP-036]` (relevé 2 :
    /// `stage014`, premier appel, dé en (0 ; 12 ; 49) = `nul_cannon`).
    pub const fn with_base(mut self, base: [i32; 3]) -> Self {
        self.base = base;
        self.show.position = Vec3::from_raw(base);
        self.dice[0].position = Vec3::from_raw(base);
        self.dice[1].position = Vec3::from_raw(base);
        self
    }

    /// Le même gestionnaire, avec l'apparition `kind` du canon (0, 1 ou 2 ; le jeu la tire au
    /// hasard) et ses tables.
    pub const fn with_intro(mut self, kind: u8, tables: IntroTables) -> Self {
        self.intro_kind = kind;
        self.intro_tables = Some(tables);
        self
    }

    /// Le même gestionnaire, la traînée des dés (`GUN_FIRE`) bouclant sur `frames` images
    /// (longueur de son animation de texture).
    pub const fn with_trail_frames(mut self, frames: i32) -> Self {
        self.effects.trail_frames = Some(frames);
        self
    }

    /// La translation y de la glissière du canon du joueur `player` au dessin (`FloatToInt`,
    /// troncature vers 0).
    pub fn slide(&self, player: usize) -> i32 {
        self.barrels[player].recoil as i32
    }

    /// Le même gestionnaire, avec le squelette du canon : la place de repos des dés est
    /// calculée à chaque rafraîchissement ([`Launcher::muzzle`]).
    pub const fn with_rig(mut self, rig: CannonRig) -> Self {
        self.rig = Some(rig);
        self
    }

    /// Le bout du canon du joueur `player` (`0x020ED308`, rappel des os du modèle du canon,
    /// pendant son dessin) : la matrice courante de la puce géométrique au moment où l'os
    /// `msh_slide` va être envoyé (base, puis `msh_arm` tourné autour de X par la visée haut /
    /// bas, puis `msh_canon` tourné autour de Z par la visée gauche / droite et écrasé), fois
    /// le vecteur du bout ([`MUZZLE_OFFSETS`]) : `0x020692DC`, produits sur 64 bits décalés
    /// de 12 (tronqués), plus la translation. Angles : `visée − 8000` sur 16 bits.
    pub fn muzzle(&self, player: usize, rig: &CannonRig) -> Vec3 {
        let barrel = &self.barrels[player];
        let angle = |aim: u16| Angle::from_raw(aim.wrapping_sub(AIM_START));
        let (pitch, yaw) = (angle(barrel.pitch), angle(barrel.yaw));
        let (ps, pc) = (pitch.sin().raw(), pitch.cos().raw());
        let (ys, yc) = (yaw.sin().raw(), yaw.cos().raw());
        let [b, a, c] = [self.base, rig.arms[player], rig.canons[player]];
        let mut ge = GeometryEngine::default();
        for command in [
            Command::Mode(2),
            Command::Identity,
            Command::Mult43([ONE, 0, 0, 0, ONE, 0, 0, 0, ONE, b[0], b[1], b[2]]),
            // `msh_arm` : rotation X (`0x02068AC0`) et sa translation de repos.
            Command::Mult43([ONE, 0, 0, 0, pc, ps, 0, -ps, pc, a[0], a[1], a[2]]),
            // `msh_canon` : rotation Z (`0x02068AF8`), translation de repos, écrasement.
            Command::Mult43([yc, ys, 0, -ys, yc, 0, 0, 0, ONE, c[0], c[1], c[2]]),
            Command::Scale(barrel.squash),
        ] {
            ge.execute(&command);
        }
        let m = ge.position.to_4x3();
        let v = MUZZLE_OFFSETS[player];
        let row = |j: usize| -> i32 {
            let sum: i64 = (0..3)
                .map(|i| i64::from(v[i]) * i64::from(m[3 * i + j]))
                .sum();
            (sum >> 12) as i32 + m[9 + j]
        };
        Vec3::from_raw([row(0), row(1), row(2)])
    }

    /// Un tour du gestionnaire (`0x020EE770`), avec les touches des deux joueurs : le canon
    /// ([`Launcher::manage`]), puis les deux dés ([`Launcher::step_dice`]) ; rend son nouvel
    /// état. Le rafraîchissement ([`Launcher::refresh`]) est appelé ensuite par l'arbitre.
    pub fn update(
        &mut self,
        touches: [Buttons; 2],
        world: Option<&CollisionWorld>,
        rand: &mut Rand,
        sounds: &mut Vec<SoundRequest>,
    ) -> Stage {
        self.manage(touches, sounds);
        self.step_dice(world, rand, sounds);
        self.stage
    }

    /// Les mises à jour des deux dés (`0x020F03DC`, dé 1 puis dé 2 ; chacun voit l'amorti de
    /// l'autre à ce moment) ; les deux posés (mode 9) : état 8. Le dé `i` joue ses rebonds sur
    /// le pupitre du Robo `i`.
    pub fn step_dice(
        &mut self,
        world: Option<&CollisionWorld>,
        rand: &mut Rand,
        sounds: &mut Vec<SoundRequest>,
    ) {
        if self.stage == Stage::Landed {
            return;
        }
        let mut modes = [0; 2];
        for (i, mode) in modes.iter_mut().enumerate() {
            let other_damping = self.dice[1 - i].damping;
            let mut around = Surroundings {
                world,
                rand: &mut *rand,
                other_damping,
            };
            *mode = self.dice[i].update(&mut around, i, sounds);
        }
        if modes == [9, 9] {
            self.stage = Stage::Landed;
        }
        // La fin du gestionnaire (`0x020EE9CC`) : une flamme de traînée derrière chaque dé en
        // vol (mode 4), à sa place ; puis le pas de tous les effets `[CRA][CONFIRMÉ EXP-053]`.
        for die in &self.dice {
            if die.mode == 4 {
                self.effects.spawn(Puff::Trail, die.position, Vec3::ZERO);
            }
        }
        self.effects.step();
    }

    /// La direction du tir du canon `barrel` (`0x020ED19C`) : `(−sin(gauche-droite) ;
    /// cos(haut-bas) ; sin(haut-bas))`, angles `visée − 8000` sur 16 bits.
    pub(crate) fn direction(barrel: &Barrel) -> Vec3 {
        let angle = |aim: u16| Angle::from_raw(aim.wrapping_sub(AIM_START));
        let (pitch, yaw) = (angle(barrel.pitch), angle(barrel.yaw));
        Vec3::new(-yaw.sin(), pitch.cos(), pitch.sin())
    }

    /// Le tir (`0x020ED6C8`, état 5) : au premier tour, chaque dé part du bout de son canon,
    /// dans la direction du canon fois la puissance (`0x02033804`) ; mode 4. À chaque tour, le
    /// recul des deux glissières, (1 − k / 20) × (−40 960,0) en flottants simples (`k` : le
    /// minuteur avant son pas) ; vrai (état 6) au tour où `k` vaut 20, le minuteur restant
    /// à 20 `[CRA][CONFIRMÉ EXP-053]`.
    fn fire(&mut self) -> bool {
        let k = self.ticks;
        if k == 0 {
            for (barrel, die) in self.barrels.iter().zip(&mut self.dice) {
                die.velocity = Self::direction(barrel).scale(Fx32::from_raw(barrel.power));
                die.set_mode(4);
            }
        }
        let recoil = (1.0 - f32::from(k) / 20.0) * -40_960.0;
        for barrel in &mut self.barrels {
            barrel.recoil = recoil;
        }
        self.ticks = k.wrapping_add(1);
        if k < 20 {
            return false;
        }
        self.ticks = 20;
        true
    }

    /// Le canon disparaît (`0x020ED658`, état 6) : rien tant que le minuteur valait au plus
    /// 12 (il vaut 20 en entrant : l'effet est immédiat) ; puis l'échelle x et z perd 0x400
    /// par tour tant qu'elle dépasse 0x19A, puis l'échelle y perd 0x333 ; vrai (état 7) quand
    /// elle devient négative `[CRA][CONFIRMÉ EXP-053]`.
    fn vanish(&mut self) -> bool {
        let k = self.ticks;
        self.ticks = k.wrapping_add(1);
        if k <= 12 {
            return false;
        }
        let scale = &mut self.show.scale;
        if scale[0] > 0x19A {
            scale[0] -= 0x400;
            scale[2] -= 0x400;
            return false;
        }
        scale[1] -= 0x333;
        scale[1] < 0
    }

    /// La fumée du tir (`0x020EC9B0`, au passage de l'état 4 à l'état 5, avant la mise à jour
    /// des dés) : pour chaque dé, six bouffées à sa place, dans la direction de son canon
    /// tournée de ±0x800 autour de Y, puis de X, puis de Z `[CRA][CONFIRMÉ EXP-053]`.
    fn fire_smoke(&mut self) {
        for (barrel, die) in self.barrels.iter().zip(&self.dice) {
            let dir = Self::direction(barrel);
            let (plus, minus) = (Angle::from_raw(0x800), Angle::from_raw(0xF800));
            for turned in [
                dir.rotate_y(plus),
                dir.rotate_y(minus),
                dir.rotate_x(plus),
                dir.rotate_x(minus),
                dir.rotate_z(plus),
                dir.rotate_z(minus),
            ] {
                self.effects.spawn(Puff::Smoke, die.position, turned);
            }
        }
    }

    /// Le rafraîchissement d'après la mise à jour (`0x020EE4C4`, appelé par l'arbitre après
    /// `0x020EE770`) : le canon affiché (place de repos des dés : pas 3b2), puis les deux dés
    /// (`0x020F0224`).
    pub fn refresh(&mut self) {
        // Le canon n'apparaît (et ne place les dés) qu'à partir de l'état 3.
        if let Some(rig) = self.rig
            && self.stage.code() >= Stage::Free.code()
        {
            for player in 0..2 {
                self.dice[player].rest = self.muzzle(player, &rig);
            }
        }
        for die in &mut self.dice {
            die.refresh();
        }
    }

    /// La partie « canon » d'un tour du gestionnaire. Ordre du jeu : saut de l'intro (touches
    /// du tour **d'avant**), lecture des touches, état, compteur d'appels. Les sons du canon
    /// vont dans `sounds` (EXP-057, `docs/re/systems/sound.md`).
    pub fn manage(&mut self, touches: [Buttons; 2], sounds: &mut Vec<SoundRequest>) -> Stage {
        if self.stage.code() < Stage::Free.code() {
            // Joueur 2, puis joueur 1 ; le second saut ne change plus rien… sauf ses sons, joués
            // une seconde fois.
            for player in [1, 0] {
                if self.keys[player].held.contains(Buttons::A) {
                    self.skip_intro(sounds);
                }
            }
        }
        for (keys, now) in self.keys.iter_mut().zip(touches) {
            keys.read(now);
        }
        match self.stage {
            Stage::Idle => self.stage = Stage::Intro,
            Stage::Intro => {
                if self.intro() {
                    self.stage = Stage::Countdown;
                }
            }
            Stage::Countdown => {
                let left = self.countdown;
                self.countdown = left.wrapping_sub(1);
                if left == 0 {
                    // Le ronronnement lent des deux canons (`0x020EE858`), puis les dés dans le
                    // canon.
                    for robo in 0..2 {
                        sounds.push(play(robo, RoboSound::CannonTurnLow));
                    }
                    self.seat_dice();
                    self.stage = Stage::Free;
                }
            }
            Stage::Free => self.aim(sounds),
            Stage::Cannon => {
                if self.cannon(sounds) {
                    // Au tir (`0x020EE8A8`–`0x020EE8F0`) : les deux ronronnements arrêtés
                    // (archives des cases 1, puis 0), puis `SE_CANO_FIRE`.
                    for sound in [RoboSound::CannonTurnHigh, RoboSound::CannonTurnLow] {
                        for robo in 0..2 {
                            sounds.push(stop_all(robo, sound));
                        }
                    }
                    sounds.push(SoundRequest::Stage(StageSound::CannonFire));
                    self.stage = Stage::Fired;
                    self.fire_smoke();
                }
            }
            Stage::Fired => {
                if self.fire() {
                    self.stage = Stage::Vanishing;
                }
            }
            Stage::Vanishing => {
                if self.vanish() {
                    self.stage = Stage::Gone;
                }
            }
            Stage::Gone => {}
            Stage::Landed => return self.stage,
        }
        self.calls = self.calls.wrapping_add(1);
        self.stage
    }

    /// L'arbitre lance le minuteur du canon (`0x020ECE20`, phase 1, état 3) : état 4.
    pub fn start_cannon(&mut self, duration: u16) {
        self.stage = Stage::Cannon;
        self.duration = duration;
        self.ticks = 0;
    }

    /// Les dés vont dans leur canon (`0x020EF488(dé, 3)`).
    fn seat_dice(&mut self) {
        for die in &mut self.dice {
            die.set_mode(DIE_IN_CANNON);
        }
    }

    /// A pendant l'intro (`0x020ECE3C`) : minuteur à 0, canon à sa place de repos, sans
    /// rotation, à l'échelle 1,0, dés dans le canon, état 3 ; puis le ronronnement rapide des
    /// deux canons.
    fn skip_intro(&mut self, sounds: &mut Vec<SoundRequest>) {
        self.ticks = 0;
        self.show = CannonShow {
            position: Vec3::from_raw(self.base),
            rot_y: 0,
            scale: [ONE; 3],
        };
        self.stage = Stage::Free;
        self.seat_dice();
        for robo in 0..2 {
            sounds.push(play(robo, RoboSound::CannonTurnHigh));
        }
    }

    /// Un tour de l'état 1 (`0x020EE3FC`) : vrai quand l'intro est finie. Le décompte
    /// descend d'abord jusqu'au seuil ; ensuite, le canon apparaît pendant 31 tours, selon
    /// son type (`M + 0x458`) : le minuteur `k` compte de 0 à 30 ; à 30, minuteur à 0 et
    /// apparition finie `[CRA][CONFIRMÉ EXP-053]` (les trois types relevés).
    fn intro(&mut self) -> bool {
        let left = self.countdown;
        self.countdown = left.wrapping_sub(1);
        if left >= self.threshold {
            return false;
        }
        let k = self.ticks;
        self.ticks = k.wrapping_add(1);
        match self.intro_kind {
            0 => self.pop(k),
            1 => self.spin(k),
            _ => self.drop(k),
        }
        if k < INTRO_POP_TURNS {
            return false;
        }
        self.ticks = 0;
        true
    }

    /// L'échelle lue dans une table, comme le jeu : arrondi au plus proche, en s'éloignant de
    /// 0, de 4 096 × la valeur, en flottants simples.
    fn table_scale(value: f32) -> i32 {
        crate::die::round_away(value)
    }

    /// Apparition 0, le « pop » (`0x020EE2AC`) : les trois échelles suivent la table ; à la
    /// fin, 1,0. (Au dernier tour, le jeu lit une case au-delà de la table, puis écrase le
    /// résultat : nous ne la lisons pas.)
    fn pop(&mut self, k: u16) {
        let i = usize::from(k & 0xFF);
        if let Some(tables) = &self.intro_tables
            && i < INTRO_TABLE_LEN
        {
            self.show.scale = [Self::table_scale(tables.pop[i]); 3];
        }
        if k >= INTRO_POP_TURNS {
            self.show.scale = [ONE; 3];
        }
    }

    /// Apparition 1, la toupie (`0x020EE1B8`) : pendant 18 tours, la rotation perd 0x293C ;
    /// ensuite elle ralentit par paliers (nombres de 16 bits sans signe) ; l'échelle gagne
    /// 0xA4 par tour tant qu'elle est sous 1,0 (elle peut dépasser d'un cran un tour) ; à la
    /// fin, rotation 0.
    fn spin(&mut self, k: u16) {
        let rot = &mut self.show.rot_y;
        if k < 18 {
            *rot = rot.wrapping_sub(0x293C);
        } else if *rot > 0x1C70 {
            *rot -= 0x18E2;
        } else if *rot > 0xE38 {
            *rot -= 0x5B0;
        } else if *rot > 0x38E {
            *rot -= 0x222;
        } else if *rot > 0xB6 {
            *rot -= 0xB6;
        }
        let scale = &mut self.show.scale;
        if scale[0] >= ONE {
            *scale = [ONE; 3];
        } else {
            for s in scale.iter_mut() {
                *s += 0xA4;
            }
        }
        if k >= INTRO_POP_TURNS {
            self.show.rot_y = 0;
        }
    }

    /// Apparition 2, la chute (`0x020EDF84`) : x et z selon une table, y selon une autre ;
    /// la hauteur `FX_Lerp(repos + 304,0 ; repos ; t)` (`0x02033754` : chaque produit arrondi),
    /// `t` lu dans la troisième. À la fin : à sa place de repos, à l'échelle 1,0.
    fn drop(&mut self, k: u16) {
        let i = usize::from(k & 0xFF);
        if let Some(tables) = &self.intro_tables
            && i < INTRO_TABLE_LEN
        {
            let xz = Self::table_scale(tables.drop_xz[i]);
            self.show.scale = [xz, Self::table_scale(tables.drop_y[i]), xz];
            let t = Fx32::from_raw(Self::table_scale(tables.drop_path[i]));
            let rest = Fx32::from_raw(self.base[1]);
            let top = rest + Fx32::from_raw(DROP_HEIGHT);
            self.show.position.y = top * (Fx32::ONE - t) + rest * t;
        }
        if k >= INTRO_POP_TURNS {
            self.show.position = Vec3::from_raw(self.base);
            self.show.scale = [ONE; 3];
        }
    }

    /// La visée des deux joueurs et la rotation des dés (états 3 et 4). A tout juste appuyé : le
    /// ronronnement passe au rapide (archive de la case 0 arrêtée, case 1) ; relâché, l'inverse
    /// (`0x020ED9CC`…, `0x020EDE74`…).
    fn aim(&mut self, sounds: &mut Vec<SoundRequest>) {
        for player in 0..2 {
            let held = self.keys[player].held;
            self.barrels[player].aim(held);
        }
        for player in 0..2 {
            let keys = self.keys[player];
            let held = keys.held.contains(Buttons::A);
            let (from, to) = (RoboSound::CannonTurnLow, RoboSound::CannonTurnHigh);
            if held && keys.pressed.contains(Buttons::A) {
                sounds.extend([stop_all(player, from), play(player, to)]);
            } else if !held && keys.released.contains(Buttons::A) {
                sounds.extend([stop_all(player, to), play(player, from)]);
            }
            self.dice[player].spin[0] = if held { SPIN_FAST } else { SPIN_SLOW };
        }
    }

    /// Un tour de l'état 4 (`0x020ED7EC`) : vrai au tir.
    fn cannon(&mut self, sounds: &mut Vec<SoundRequest>) -> bool {
        self.aim(sounds);
        let (ticks, duration) = (i32::from(self.ticks), i32::from(self.duration));
        // Les 8 derniers tours : un appui sur A, si la chance est encore là, donne la
        // puissance.
        if ticks > duration - 8 {
            for player in 0..2 {
                if self.keys[player].pressed.contains(Buttons::A) && self.barrels[player].boost_open
                {
                    self.barrels[player].power = BOOSTED_POWER;
                    self.dice[player].boosted = 1;
                }
            }
        }
        // Les 9 derniers tours : le canon s'écrase (joueur 2 d'abord, comme le jeu), et un
        // appui sur A referme la chance (un appui au 9ᵉ tour avant la fin la perd donc).
        if ticks > duration - 9 {
            for player in [1, 0] {
                let squash = &mut self.barrels[player].squash;
                squash[0] += SQUASH_STEP;
                squash[1] -= SQUASH_STEP;
                squash[2] += SQUASH_STEP;
            }
            for player in 0..2 {
                if self.keys[player].pressed.contains(Buttons::A) {
                    self.barrels[player].boost_open = false;
                }
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
        if ticks < duration {
            return false;
        }
        self.ticks = 0;
        // La fin du minuteur arrête déjà les deux ronronnements (archives des cases 0 et 1 du
        // joueur 1, puis du joueur 2, `0x020EDC30`–`0x020EDC60`) ; le gestionnaire les arrêtera
        // une seconde fois au tir.
        for robo in 0..2 {
            for sound in [RoboSound::CannonTurnLow, RoboSound::CannonTurnHigh] {
                sounds.push(stop_all(robo, sound));
            }
        }
        for barrel in &mut self.barrels {
            barrel.squash = [ONE; 3];
        }
        true
    }
}

/// Jouer la case `sound` du pupitre du Robo `robo`.
fn play(robo: usize, sound: RoboSound) -> SoundRequest {
    SoundRequest::Play { robo, sound }
}

/// Arrêter, sans fondu, toutes les séquences de la case `sound` du Robo `robo` (`RoboSeStopArc`).
fn stop_all(robo: usize, sound: RoboSound) -> SoundRequest {
    SoundRequest::StopAll {
        robo,
        sound,
        fade: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_aim_overshoots_once_then_clamps() {
        let mut barrel = Barrel::start(Fx32::from_raw(0x3800));
        let mut seen = Vec::new();
        for _ in 0..7 {
            barrel.aim(Buttons::DOWN);
            seen.push(barrel.pitch);
        }
        // Relevé 1, scène « bas » : 9 500, 11 000, … 15 500, 17 000, puis 16 000.
        assert_eq!(seen, [9500, 11_000, 12_500, 14_000, 15_500, 17_000, 16_000]);
        for _ in 0..20 {
            barrel.aim(Buttons::UP | Buttons::RIGHT);
        }
        assert_eq!((barrel.pitch, barrel.yaw), (0, 0));
    }

    #[test]
    fn a_press_counts_only_in_the_last_seven_turns() {
        // Le minuteur vaut `t` au tour où A est appuyé.
        let boosted_at = |t: u16| {
            let mut launcher = Launcher::new([Fx32::from_raw(0x3800); 2]);
            launcher.start_cannon(CANNON_TURNS);
            for turn in 0..=CANNON_TURNS {
                let a = if turn == t { Buttons::A } else { Buttons::NONE };
                launcher.update(
                    [a, Buttons::NONE],
                    None,
                    &mut Rand::from_seed(0),
                    &mut Vec::new(),
                );
            }
            launcher.barrels[0].power == BOOSTED_POWER
        };
        // 75 − 8 = 67 : trop tôt (la chance se referme sans puissance) ; 68 à 75 : puissance.
        assert!(!boosted_at(66));
        assert!(!boosted_at(67));
        assert!(boosted_at(68));
        assert!(boosted_at(75));
    }
}
