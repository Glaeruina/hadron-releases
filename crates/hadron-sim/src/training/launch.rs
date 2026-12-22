//! Le lancement depuis le cube (Phase 8, sous-étape 5, palier 6, pas 6b ; dans `hadron-sim`
//! depuis le palier 2 de l'intermède « ménage et optimisation », 2026-11-22) : le vrai combat
//! de `stage001` commence par l'intro, le canon, le vol des dés et la sortie des Robos, avant
//! le combat de [`Training`].
//!
//! Image : deux joueurs d'une même équipe. L'arbitre du lancement (`crate::kickoff`, vérifié
//! au bit près contre le jeu) mène le jeu tant que les Robos sont dans leurs dés ; quand un
//! Robo sort, il le passe à [`Training`], qui le fait combattre (`UpdateRobo`) ; quand les
//! deux sont dehors, l'arbitre du lancement s'efface et le combat continue seul.
//!
//! L'adversaire vise son canon et martèle A dans son dé avec l'IA du jeu, s'il a un profil
//! (`crate::ai`, Phase 10, sous-étape 10.3 : identique au jeu, EXP-061) ; sorti, son IA factice
//! se bat (10.4). Un Robo qui se déploie peut être touché : le coup le
//! fait sortir aussitôt, ses PV et sa réaction viennent à son premier pas de combat
//! `[CRA][CONFIRMÉ EXP-034]` (relevé 11 ; demande du développeur). Hors des tests de
//! l'arbitre, ce qui suit est du niveau L2 : le générateur est celui de [`Training`] (pas celui
//! du jeu), et un Robo dans son dé n'est pas repoussé.
//!
//! Les données sont lues dans la ROM par `hadron_assets::load_launch` ; les marionnettes du lancement sont dessinées par
//! `hadron_client::launch::puppets`.

use std::sync::Arc;

use hadron_fx::{Angle, Fx32, Vec3};

use super::mind::{FoeMind, Seats};
use super::{ArenaGate, Training};
use crate::ai::{Profile, Situation};
use crate::bout::{Bout, Fade};
use crate::camera::{Camera, CameraView, IntroPath};
use crate::charge::ChargeParams;
use crate::kickoff::{Body, Fighters, Kickoff, Phase, Setting};
use crate::launch::{CannonRig, IntroTables, Launcher};
use crate::pose::{BodyRig, Clip};
use crate::rider::Rider;
use crate::walk::Terrain;
use crate::{Buttons, Rand};

/// La caméra de chaque joueur au premier tour de l'intro `[CRA][CONFIRMÉ EXP-034]` (relevé 10,
/// les deux fiches, les cinq scènes) : œil (0 ; 16,12 ; 14,78), point visé (0 ; 10,0 ; 0),
/// inclinaison voulue `0x1C00`, `cam + 0x6C` = 16,0 ; le reste à 0. Elle est aussitôt
/// remplacée par l'os de l'intro (mode 1).
pub const LAUNCH_CAMERA: Camera = Camera {
    eye: Vec3::from_raw([0, 66_032, 60_544]),
    target: Vec3::from_raw([0, 40_960, 0]),
    pitch: Angle::from_raw(0x1C00),
    angle: Angle::ZERO,
    yaw: Angle::ZERO,
    yaw_speed: 0,
    distance: Fx32::from_raw(65_536),
    view: CameraView::Overhead,
    fade: Fx32::ZERO,
    clock: Fx32::ZERO,
};

/// Ce qu'il faut savoir du corps d'un Robo pour le lancement.
#[derive(Clone, Debug)]
pub struct LaunchBody {
    pub rig: BodyRig,
    pub clips: Vec<Option<Clip>>,
    /// L'échelle du corps (`[body + 0x244]`).
    pub scale: i32,
    /// `[body + 0x184]`.
    pub marker: i16,
    /// La taille du corps (`[body + 0x248]`) : celle du canon et du dé.
    pub size: Fx32,
}

/// Ce que le lancement lit dans la ROM, une fois pour toutes.
#[derive(Clone, Debug)]
pub struct LaunchData {
    pub intro: IntroPath,
    pub cannon: CannonRig,
    /// Notre corps, puis celui de l'adversaire.
    pub bodies: [LaunchBody; 2],
    /// Les places du lancement dans l'arène.
    pub site: LaunchSite,
    /// Les tables des apparitions du canon et la longueur de l'animation de la traînée des
    /// dés (EXP-053).
    pub intro_tables: IntroTables,
    pub trail_frames: Option<i32>,
    /// L'apparition du canon imposée (option d'essai) ; `None` : tirée au hasard.
    pub cannon_intro: Option<u8>,
    /// Le profil d'IA de l'adversaire (sa fiche `perform/commander`) ; `None` : il ne touche
    /// ni à son canon ni à son dé, et se bat avec l'IA factice.
    pub foe_profile: Option<Profile>,
    /// Les réglages de son attaque chargée (fiche du corps + 0x250), pour la prédiction de son
    /// cerveau ; `None` : il n'en a pas.
    pub foe_charge: Option<ChargeParams>,
}

impl LaunchData {
    /// Les mêmes données, l'apparition du canon imposée à `kind` (0, 1 ou 2), ou tirée au
    /// hasard (`None`).
    pub fn with_cannon_intro(mut self, kind: Option<u8>) -> Self {
        self.cannon_intro = kind;
        self
    }
}

/// Où se joue le lancement depuis le cube.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchSite {
    /// La place de chaque Robo (le nôtre, puis l'adversaire) au premier tour de l'intro.
    pub starts: [Vec3; 2],
    /// La base du canon (`M + 0x00` du gestionnaire des dés).
    pub cannon: Vec3,
}

impl LaunchSite {
    /// Le lancement de `stage001` `[CRA][CONFIRMÉ EXP-034]` (relevé 10, les cinq scènes) :
    /// départs (∓60 ; 0 ; −10), canon en (0 ; 14 ; 0).
    pub const STAGE001: LaunchSite = LaunchSite {
        starts: [
            Vec3::from_raw([-245_760, 0, -40_960]),
            Vec3::from_raw([245_760, 0, -40_960]),
        ],
        cannon: Vec3::from_raw(crate::launch::CANNON_BASE),
    };
}

/// Le lancement en cours.
#[derive(Clone, Debug)]
pub struct Launch {
    data: Arc<LaunchData>,
    pub kickoff: Kickoff,
    /// Tours de boucle joués depuis le premier tour de l'intro : le compteur de boucle du
    /// jeu, que [`Bout`] reprend au coup d'envoi (la parité du ralenti du KO en dépend).
    pub turns: u32,
    /// Le Robo `i` est déjà passé à [`Training`].
    out: [bool; 2],
    /// Nos touches telles que notre Robo les garde (`S + 0x3AC0`), que l'IA lit avant
    /// l'arbitre : celles données au canon à chaque tour de la phase 1, nulles sinon
    /// `[CRA][CONFIRMÉ EXP-061]`.
    copied: Buttons,
    /// Le KO déclaré pendant le lancement (le guetteur des phases 3 et 4) : [`Training`] mène
    /// la suite, déjà en KO.
    ko: bool,
}

/// Le pas du combat du lancement, mené par [`Training`] ([`Fighters`]) : un Robo encore dans
/// son dé y « se déploie » ([`Training::deploying`] : on peut le toucher, sa boîte garde les
/// coups) ; à sa sortie, il est passé au combat.
struct Crew<'a> {
    training: &'a mut Training,
    out: &'a mut [bool; 2],
    /// Les boutons de l'IA de l'adversaire à ce tour (ceux qu'il lit dans son dé).
    foe_pad: Buttons,
    /// Les Robos déjà sortis au début du tour. Un Robo qui sort pendant ce tour (au pas de son
    /// dé) ne fait son premier pas de combat qu'au tour suivant ; à ce tour, il se déploie
    /// encore, et le pas de l'autre a bien lieu `[CRA][CONFIRMÉ EXP-062]`.
    out_before: [bool; 2],
}

impl Crew<'_> {
    /// Les Robos tout juste sortis passent au combat ; ceux encore dans leur dé se déploient,
    /// à la place et avec le centre que l'arbitre leur donne.
    fn sync(&mut self, riders: &[Rider; 2], called: usize) {
        for (i, rider) in riders.iter().enumerate() {
            if rider.aboard == 3 && !self.out[i] && (self.out_before[i] || i == called) {
                self.release(rider, i);
            }
            if !self.out[i] {
                self.hold(rider, i);
            }
        }
    }
}

impl Crew<'_> {
    /// Le Robo `i`, encore dans son dé, s'y tient : sa place, son centre et son drapeau sont
    /// ceux que l'arbitre lui donne.
    fn hold(&mut self, rider: &Rider, i: usize) {
        let t = &mut *self.training;
        t.deploying[i] = Some(rider.center);
        t.set_center(i, rider.center);
        if i == 0 {
            t.mover.walker.position = rider.position;
            // Dans son dé, le Robo est « en l'air » (`S + 1` = 2) : l'IA de l'adversaire le lit
            // (classe de son mouvement, EXP-062).
            t.mover.walker.flag = rider.ground_flag;
        } else {
            t.target = rider.position;
        }
    }

    /// Le Robo `i`, sorti de son dé, passe au combat : sa place, son état, sa pose et son seau
    /// d'usure sont ceux que l'arbitre lui a laissés. Le seau vaut `[body + 0x184] − 1` dans le
    /// dé et 0 à une sortie normale ; sorti par un coup, il reste plein moins 1 : ce coup, payé
    /// au premier pas, le fait déborder (DOWN) `[CRA][CONFIRMÉ EXP-062]` (scène `charge`).
    fn release(&mut self, rider: &Rider, i: usize) {
        let t = &mut *self.training;
        self.out[i] = true;
        t.deploying[i] = None;
        t.set_center(i, rider.center);
        if i == 0 {
            t.mover = rider.mover();
            t.animator = rider.animator();
            t.health.wear = rider.marker;
        } else if let Some(foe) = &mut t.foe {
            foe.health.wear = rider.marker;
            // Sa place aussi : notre ligne de vue de ce tour la vise (EXP-062 : sa place du tour
            // d'avant, dans le dé, était cachée par le décor).
            t.target = rider.position;
            foe.mover = rider.mover();
            foe.animator = rider.animator();
            *foe = foe.clone().posed();
        }
    }
}

impl Fighters for Crew<'_> {
    fn rand(&mut self) -> &mut Rand {
        &mut self.training.rand
    }

    fn in_die(&mut self, i: usize, _: &[Rider; 2]) -> (u16, i16) {
        let t = &*self.training;
        match i {
            0 => (t.raw_pad().held.bits(), t.mailbox.kind),
            _ => (
                self.foe_pad.bits(),
                t.armament.as_ref().map_or(0, |a| a.foe.kind),
            ),
        }
    }

    fn fight_starts(&mut self) {
        // Notre Robo seul (`local_3c[robo_index]`) : l'adversaire automatique, lui, touche
        // l'écran par son IA.
        if let Some(fusion) = self.training.fusion.as_mut()
            && fusion.soul.automatic
        {
            fusion.soul.try_activate(crate::soul::FUSION_MODE);
        }
    }

    fn fight(&mut self, i: usize, riders: &[Rider; 2], cameras: &[Camera; 2]) -> Vec3 {
        self.sync(riders, i);
        let t = &mut *self.training;
        // Un seul pas de `Training` par tour : il fait combattre tous les Robos sortis, dans
        // l'ordre du jeu (le nôtre, puis l'adversaire). Il est fait au premier Robo sorti.
        let first_out = (0..2).find(|&k| self.out[k]);
        if first_out == Some(i) {
            [t.camera, t.foe_camera] = *cameras;
            t.sees = t.look();
            t.step();
        }
        match i {
            0 => t.ours(),
            _ => t.target,
        }
    }
}

impl Launch {
    /// Le lancement au premier tour de l'intro : les deux Robos de `training` se déploient
    /// (boîtes aux lettres ouvertes : on peut les toucher dans leur dé, EXP-034 relevé 11),
    /// la caméra est confiée à l'arbitre.
    pub fn start(data: Arc<LaunchData>, training: &mut Training) -> Self {
        // Le type d'apparition du canon, tiré au hasard à la création du gestionnaire comme
        // le jeu (`0x020EEB3C`, `RandNext(3)`), mais par notre générateur (L2).
        // Le tirage a lieu même quand l'option impose le type : le générateur avance pareil.
        let drawn = training.rand.draw(3) as u8;
        let kind = data.cannon_intro.unwrap_or(drawn);
        let mut launcher = Launcher::new([data.bodies[0].size, data.bodies[1].size])
            .with_rig(data.cannon)
            .with_base(data.site.cannon.raw())
            .with_intro(kind, data.intro_tables);
        if let Some(frames) = data.trail_frames {
            launcher = launcher.with_trail_frames(frames);
        }
        let riders = data.site.starts.map(Rider::start);
        let heights = [training.heights.0, training.heights.1];
        // Notre vue du combat (REAR si *System* le dit) : les plans du lancement ne la lisent pas.
        let ours = Camera {
            view: training.camera.view,
            ..LAUNCH_CAMERA
        };
        let kickoff = Kickoff::new(launcher, riders, [ours, LAUNCH_CAMERA], heights);
        training.camera = ours;
        training.foe_camera = LAUNCH_CAMERA;
        training.hold_camera = true;
        // Les pièces mobiles attendent le combat (EXP-036, relevé 10).
        training.arena_gate = ArenaGate::Closed;
        training.target = riders[1].position;
        training.mover.walker.position = riders[0].position;
        training.deploying = riders.map(|r| Some(r.center));
        training.mailbox.open = 1;
        if let Some(armament) = &mut training.armament {
            armament.foe.open = 1;
        }
        // Le vrai combat sort du noir : le fondu part de −16,0, +1,0 par tour, vers 0 (le même
        // que le retour de la scène de la Fusion pure), avancé à chaque tour par les
        // gestionnaires du lancement (`0x020EC210`) `[CRA][CONFIRMÉ EXP-044, relevé 2]`.
        training.bout.fade = Fade::FIGHT_START;
        // L'esprit de l'adversaire, s'il a un profil, vit dans `training` (lancement et combat).
        if let Some(profile) = data.foe_profile {
            training.mind = Some(FoeMind::new(profile, data.foe_charge));
        }
        Self {
            data,
            kickoff,
            turns: 0,
            out: [false; 2],
            copied: Buttons::NONE,
            ko: false,
        }
    }

    /// Vrai une fois le coup d'envoi donné : [`Training`] mène seul la suite.
    pub fn done(&self) -> bool {
        self.kickoff.phase == Phase::Fight || self.ko
    }

    /// Un tour de boucle du lancement, avec les boutons tenus de notre manette (la croix
    /// vise le canon, A donne la puissance puis martèle dans le dé). L'adversaire ne touche
    /// ni à son canon ni à son dé ; sorti, il se bat (même pendant notre déploiement). Au
    /// coup d'envoi, `training` reprend la caméra du joueur 1 et le compteur de boucle.
    pub fn tick(&mut self, training: &mut Training) {
        let held = training.raw_pad().held;
        // L'arène est partagée (`Arc`) : une copie du pointeur laisse `training` libre.
        let terrain: Option<Arc<Terrain>> = training.terrain.clone();
        let data = &self.data;
        let bodies = [0, 1].map(|i| Body {
            rig: &data.bodies[i].rig,
            clips: &data.bodies[i].clips,
            scale: data.bodies[i].scale,
            marker: data.bodies[i].marker,
        });
        let setting = Setting {
            world: terrain.as_deref().map(|t| &t.world),
            intro: &data.intro,
            // Les bornes du lacet de l'arène (`stage033` en a).
            camera: training.camera_params,
            bodies,
        };
        // L'IA de l'adversaire pense avant l'arbitre et ses dés : ils lisent le générateur tel
        // qu'elle l'a laissé (EXP-061) ; sortie et rendue au combat, elle s'y bat (palier 6).
        let situation = match self.kickoff.riders[1].aboard {
            0 => Situation::Cannon {
                launcher: &self.kickoff.launcher,
                player: 1,
                world: setting.world,
                other_held: self.copied,
            },
            1 => Situation::Flying,
            2 => Situation::InDie,
            _ => Situation::Fighting,
        };
        // Avant que l'IA ne pense, chaque Robo est là où le cerveau du jeu le lit : sorti au tour
        // d'avant, il passe au combat (le cerveau du jeu le voit déjà sorti, cas 3, à ce tour :
        // le tour charnière, palier 6b) ; encore dans son dé, il s'y tient.
        let out_before = self.kickoff.riders.map(|r| r.aboard == 3);
        let mut early = Crew {
            training: &mut *training,
            out: &mut self.out,
            foe_pad: Buttons::NONE,
            out_before,
        };
        let mut fresh = [false; 2];
        for (i, rider) in self.kickoff.riders.iter().enumerate() {
            if out_before[i] && !early.out[i] {
                early.release(rider, i);
                fresh[i] = true;
            } else if !early.out[i] {
                early.hold(rider, i);
            }
        }
        let seats = Seats {
            riders: &self.kickoff.riders,
            released: self.out,
            fresh,
        };
        let foe_pad = training.mind_step(Some(seats), situation);
        self.copied = if self.kickoff.phase == Phase::Cannon {
            held
        } else {
            Buttons::NONE
        };
        // Le gestionnaire des phases 3 et 4 (`0x020E8588`) a son guetteur du KO.
        let dice_handler = matches!(self.kickoff.phase, Phase::Dice | Phase::Opening);
        // Le pas du fondu de ce tour (fait par chaque gestionnaire du lancement, en tête).
        training.bout.fade.advance();
        let out_before = self.kickoff.riders.map(|r| r.aboard == 3);
        let mut crew = Crew {
            training,
            out: &mut self.out,
            foe_pad,
            out_before,
        };
        // Un tour sans pas du combat (Robos encore dans leur dé) ne garde pas les sons du tour
        // d'avant ; un tour avec pas les remplit (`Training::step`, vidé à son début).
        crew.training.sounds.clear();
        self.kickoff
            .tick(&setting, [held, foe_pad], [held, foe_pad], &mut crew);
        // Les sons du lancement passent devant ceux du pas du combat de ce tour (le gestionnaire
        // et les dés viennent avant) ; les efforts du Robo 2 dans son dé, après le combat du
        // Robo 1 sorti (`0x020E9638` : Robo 1 puis Robo 2) `[CRA][code lu]`.
        let sounds = &self.kickoff.sounds;
        let (before, after) = sounds.split_at(self.kickoff.fight_sounds_at.unwrap_or(sounds.len()));
        training.sounds.splice(0..0, before.iter().copied());
        training.sounds.extend_from_slice(after);
        // La caméra de l'arbitre, celle que l'on voit pendant tout le lancement.
        [training.camera, training.foe_camera] = self.kickoff.cameras;
        // Le dessin de l'arène de ce tour pose le décor (une fois) et rafraîchit un repère de
        // l'IA.
        training.pose_decor();
        training.refresh_waypoints();
        // Notre Robo pas encore sorti : le jeu le dessine aussi dans son dé, puis le teinte selon
        // sa saleté (`ApplyPartTint`) pour le dessin suivant, comme au combat
        // `[CRA][CONFIRMÉ EXP-070 : polygones du lancement relevés]`. Sorti, le pas du combat
        // le fait.
        if !self.out[0] {
            training.paint_ours();
        }
        self.turns += 1;
        // Le guetteur des phases 3 et 4, après le pas du combat (`0x020E88C8`, comme celui de
        // la phase 5) : un Robo à 0 PV ou moins déclare le KO à ce tour, même celui où les deux
        // Robos viennent de sortir (la phase 6 écrase la 5) `[CRA][code lu ; CONFIRMÉ EXP-071 :
        // relevé de la récompense de girlb, KO au tour de la sortie]`.
        if dice_handler {
            let mut bout = Bout::new(training.bout.no_ko, self.turns);
            let (mut ours, mut theirs) = (training.health.hp, training.foe_hp());
            bout.watch([&mut ours, &mut theirs], crate::hit::START_HP);
            training.health.hp = ours;
            training.set_foe_hp(theirs);
            if matches!(bout.phase, crate::bout::Phase::Ko { .. }) {
                training.bout = bout;
                training.sounds.push(crate::sound::SoundRequest::Music(
                    crate::sound::Music::Stop {
                        fade: super::KO_MUSIC_FADE,
                    },
                ));
                training.hold_camera = false;
                self.ko = true;
                return;
            }
        }
        if self.done() {
            // Le coup d'envoi : `Training` reprend la caméra (vitesse du lacet donnée) et le
            // compteur de boucle.
            training.hold_camera = false;
            training.bout = Bout::new(training.bout.no_ko, self.turns);
            training.arena_gate = ArenaGate::OpensNextTurn;
        }
    }

    /// Le Robo `i` tel que l'arbitre le tient (place, dé, animation de dé).
    pub fn rider(&self, i: usize) -> &Rider {
        &self.kickoff.riders[i]
    }

    /// La taille du corps du Robo `i` (`body + 0x248`) : celle de son dé et de l'ombre du dé.
    pub fn body_size(&self, i: usize) -> Fx32 {
        self.data.bodies[i].size
    }

    /// Le Robo `i` est déjà passé au combat.
    pub fn released(&self, i: usize) -> bool {
        self.out[i]
    }

    /// Le Robo `i` se voit : sorti, ou dans son dé ouvert (fermé, le dé le cache ; avant le
    /// tir, il n'est pas encore dans l'arène `[CRA][CONFIRMÉ EXP-053]` : lancement dessiné identique au
    /// jeu polygone par polygone sur 371 relevés, juge `launch_frames`). Au tour
    /// de sa sortie (`S + 2` = 3), pas encore rendu au combat, le jeu le dessine déjà, dans la
    /// dernière pose de son dé `[CRA][CONFIRMÉ EXP-070 : captures]`.
    pub fn visible(&self, i: usize) -> bool {
        self.out[i] || self.kickoff.riders[i].aboard >= 2
    }

    /// La place du Robo `i` à dessiner : celle de `training` une fois sorti, sinon celle que
    /// tient l'arbitre.
    pub fn position(&self, i: usize, training: &Training) -> Vec3 {
        match (i, self.out[i]) {
            (0, true) => training.ours(),
            (_, true) => training.target,
            _ => self.kickoff.riders[i].position,
        }
    }
}
