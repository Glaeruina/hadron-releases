//! Les animations des Robos : laquelle jouer, à quelle image, et la correction du bassin.
//!
//! Image : un montreur de marionnettes. La simulation dit ce que fait le Robo (il attend, il
//! marche, il court, il saute) ; le montreur choisit le bon mouvement de marionnette et
//! l'avance d'une image à chaque pas.
//!
//! C'est du **rendu** : rien ici ne change le combat (ADR-0001).
//!
//! **Notre Robo** montre ce que la simulation décide au bit près (`hadron_sim::animation`,
//! EXP-019 relevé 14 : [`Actor::show`] ; regard et arrêt vérifiés contre `facing_trace` et
//! `observe_trace` dans `tests/training.rs`). Les rôles devinés ([`Role::from_motion`]) ne
//! servent plus qu'à **l'adversaire**, dont l'animation dépend de son IA (Phase 10).

use hadron_assets::RoboScene;
use hadron_fx::{Fx32, Vec3};
use hadron_sim::animation::Animator;

/// Les rôles d'animation utilisés, par numéro de case dans la table du corps
/// (`perform/body_motion_lo/<corps>.bin`, `hadron_assets::body_motion_names`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Case 11, `NRM_STANCE` : la garde.
    Stance = 11,
    /// Case 12, `NRM_WALK`.
    Walk = 12,
    /// Case 13, `NRM_RUN_M`.
    Run = 13,
    /// Case 2, `AIM_BAK_WALK` : reculer en regardant l'adversaire.
    BackWalk = 2,
    /// Case 3, `AIM_BAK_RUN_M`.
    BackRun = 3,
    /// Case 5, `WPN_STANCE` : la garde arme pointée, à l'arrêt, adversaire en vue (état 5 du
    /// jeu, relevé 21).
    WpnStance = 5,
    /// Case 6, `WPN_R90` : pivoter en visant (état 6, compteur de virage négatif).
    TurnRight = 6,
    /// Case 7, `WPN_L90` : pivoter dans l'autre sens (état 7, compteur positif).
    TurnLeft = 7,
    /// Case 16, `NRM_JUMP_M`.
    Jump = 16,
    /// Case 17, `LANDING` : la reprise à l'atterrissage.
    Landing = 17,
}

impl Role {
    /// Tous les rôles chargés par le client.
    pub const ALL: [Role; 10] = [
        Role::Stance,
        Role::Walk,
        Role::Run,
        Role::BackWalk,
        Role::BackRun,
        Role::Jump,
        Role::Landing,
        Role::WpnStance,
        Role::TurnRight,
        Role::TurnLeft,
    ];

    /// L'animation boucle-t-elle ? Le saut et l'atterrissage restent sur leur dernière
    /// image ; les pivots bouclent (plusieurs virages de suite) `[INCONNU]` (mode film d'un
    /// adversaire non simulé seulement, jamais comparé au jeu).
    fn loops(self) -> bool {
        matches!(
            self,
            Role::Stance
                | Role::Walk
                | Role::Run
                | Role::BackWalk
                | Role::BackRun
                | Role::TurnRight
                | Role::TurnLeft
        )
    }
}

impl Role {
    /// Le rôle d'un Robo dont on ne connaît que les positions (l'adversaire d'un film)
    /// (approximation du mode film, pas une règle du jeu : un adversaire simulé montre
    /// l'animation décidée par son chef d'orchestre, EXP-022), avec la direction vers laquelle il s'est déplacé : au-dessus du sol →
    /// `Jump` ; immobile → `Stance` ; sinon `Run` au-delà de 13/16 de 2,0 par pas (vitesse
    /// maximale de l'adversaire de l'arène de test, relevé 14), `Walk` en dessous.
    pub fn from_motion(before: Vec3, after: Vec3, floor: Fx32) -> (Role, Option<Vec3>) {
        let moved = Vec3::new(after.x - before.x, Fx32::ZERO, after.z - before.z);
        let direction = moved.is_nonzero().then_some(moved);
        if after.y > floor {
            return (Role::Jump, direction);
        }
        let step = moved.length().raw();
        let role = match step {
            0 => Role::Stance,
            s if i64::from(s) * 16 > 8192 * 13 => Role::Run,
            _ => Role::Walk,
        };
        (role, direction)
    }
}

/// Le regard d'un Robo : la direction vers laquelle son modèle est tourné (`S + 0xF4` ; le
/// jeu en tire la rotation du modèle `S + 0x104`). Pour notre Robo, celui que la simulation a
/// calculé ; pour l'adversaire, la direction de son dernier déplacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facing {
    /// Le vecteur de regard.
    pub look: Vec3,
}

/// Les marionnettes après un pas de `training` : notre Robo **tel que la simulation l'a
/// décidé** (état, image, regard : `Training::animator`, au bit près) ; l'adversaire aussi
/// s'il est simulé (`Training::foe`), sinon (film) selon ses déplacements (`enemy_before` = sa
/// position avant le pas ; son animation dépend de son IA, Phase 10 : rôle deviné).
pub fn puppets_step(
    actors: &mut (Actor, Actor),
    training: &hadron_sim::training::Training,
    enemy_before: Vec3,
) {
    let t = training;
    match t.on_stage() {
        Some(stage) => actors.0.show_stage(&stage),
        None => actors.0.show(&t.animator),
    }
    // Un adversaire simulé montre, lui aussi, ce que son chef d'orchestre décide (EXP-022).
    if let Some(foe) = &t.foe {
        actors.1.show(&foe.animator);
        return;
    }
    let (role, moved) = Role::from_motion(enemy_before, t.target, hadron_sim::training::FLOOR);
    actors.1.step(role);
    if let Some(direction) = moved {
        actors.1.facing.look = direction;
    }
}

/// Hauteur de bassin pour laquelle les animations communes sont faites : `0x5300` = 5,1875
/// `[CRA][CONFIRMÉ]` (code `0x020F4D80`–`0x020F4DB4`, et `tools/bizhawk-lua/root_trace.lua`).
const REFERENCE_PELVIS: f32 = 5.1875;

/// Un Robo et sa marionnette : son modèle (avec ses animations), l'animation jouée, l'image.
pub struct Actor {
    pub scene: RoboScene,
    /// Nom de l'animation de chaque rôle (table du corps), dans l'ordre de `Role::ALL`.
    names: Vec<String>,
    /// Rôle et numéro (dans `scene.animations`) de l'animation jouée.
    current: Option<(Role, usize)>,
    frame: usize,
    /// La table des animations du corps (une case par état du jeu).
    table: Vec<String>,
    /// L'animation de l'état 37 (attaque chargée en l'air, `ATK_UG05B`), hors de la table :
    /// la case 37 y est `DICE_TOP_BS`, qui sert à l'état 38 (EXP-037). `None` pour les corps
    /// sans cette attaque.
    alt_attack: Option<String>,
    /// Ce que la simulation a décidé ([`Actor::show`]) : numéro de l'animation et image.
    /// Prioritaire sur le rôle deviné.
    exact: Option<(usize, usize)>,
    /// Vers où le modèle est tourné.
    pub facing: Facing,
    /// L'échelle du dessin, `[body + 0x244]` (1,0 ; 1,3 ou 1,5), en `f32`.
    pub scale: f32,
}

impl Actor {
    /// `table` : la table des animations du corps (`body_motion_names`).
    pub fn new(scene: RoboScene, table: &[String]) -> Self {
        let names = Role::ALL
            .iter()
            .map(|&r| table.get(r as usize).cloned().unwrap_or_default())
            .collect();
        Self {
            scene,
            names,
            current: None,
            frame: 0,
            table: table.to_vec(),
            alt_attack: None,
            exact: None,
            facing: Facing {
                look: hadron_sim::training::START_DIRECTION,
            },
            scale: 1.0,
        }
    }

    /// Le même Robo, dessiné à l'échelle `raw` (fx32 de sa fiche, `Body::model_scale`).
    pub fn with_scale(mut self, raw: i32) -> Self {
        // fx32 : 12 bits après la virgule, 4 096 = 1,0.
        self.scale = raw as f32 / 4096.0;
        self
    }

    /// Le même Robo, avec l'animation `name` pour l'état 37 (son attaque chargée en l'air,
    /// chargée hors de la table ; voir `hadron_assets::alt_attack_name`).
    pub fn with_alt_attack(mut self, name: Option<String>) -> Self {
        self.alt_attack = name;
        self
    }

    /// Le nom de l'animation jouée dans l'état `state` : la case de la table, sauf l'état 37
    /// d'un corps qui a l'attaque en l'air.
    fn state_animation(&self, state: i32) -> Option<&String> {
        if state == hadron_sim::charge::ALT_ATTACK_STATE
            && let Some(name) = &self.alt_attack
        {
            return Some(name);
        }
        self.table.get(usize::try_from(state).ok()?)
    }

    /// Retour au départ : aucune animation, regard d'origine (pour rejouer un film).
    pub fn reset(&mut self) {
        self.current = None;
        self.frame = 0;
        self.exact = None;
        self.facing = Facing {
            look: hadron_sim::training::START_DIRECTION,
        };
    }

    /// Montre ce que la simulation a décidé (`hadron_sim::animation`, EXP-019 relevé 14) :
    /// l'animation de la case de l'état, l'image de l'horloge (partie entière : le rendu
    /// n'interpole pas encore entre deux images, L2 à l'écran ; la simulation, elle, pose
    /// le Robo au bit près), l'orientation du regard.
    pub fn show(&mut self, animator: &Animator) {
        self.facing.look = animator.look;
        let name = self.state_animation(animator.state);
        let found = name.and_then(|n| self.scene.animations.iter().position(|a| &a.name == n));
        self.exact = found.map(|a| {
            let count = self.scene.animations[a].frames.len();
            let frame = animator.frame(u16::try_from(count).unwrap_or(u16::MAX)) >> 12;
            (
                a,
                usize::try_from(frame)
                    .unwrap_or(0)
                    .min(count.saturating_sub(1)),
            )
        });
    }

    /// Montre le Robo sur le théâtre de la scène de la Fusion pure : l'animation de la case 34
    /// (`SB_*`) à l'image dessinée, tourné de 45° (EXP-032).
    pub fn show_stage(&mut self, stage: &hadron_sim::soul::Stage) {
        let Some((_, frame)) = stage.shown else {
            return;
        };
        self.facing.look = stage.look();
        let found = self
            .table
            .get(hadron_sim::soul::STAGE_STATE)
            .and_then(|n| self.scene.animations.iter().position(|a| &a.name == n));
        self.exact = found.map(|a| {
            let count = self.scene.animations[a].frames.len();
            let image = usize::try_from(frame >> 12).unwrap_or(0);
            (a, image.min(count.saturating_sub(1)))
        });
    }

    /// Montre l'animation de la case `slot` de la table du corps à l'horloge `clock` (fx32 :
    /// 4 096 = une image ; partie entière, comme [`Actor::show`]), regard `look` : le Robo
    /// dans son dé ouvert (`DICE_*`, cases 37 à 42, palier 6 d'EXP-034).
    pub fn show_slot(&mut self, slot: usize, clock: i32, look: Vec3) {
        self.facing.look = look;
        let found = self
            .table
            .get(slot)
            .and_then(|n| self.scene.animations.iter().position(|a| &a.name == n));
        self.exact = found.map(|a| {
            let count = self.scene.animations[a].frames.len();
            let image = usize::try_from(clock >> 12).unwrap_or(0);
            (a, image.min(count.saturating_sub(1)))
        });
    }

    /// Joue l'animation du rôle `role` ; si c'est déjà elle, continue sans recommencer.
    pub fn play(&mut self, role: Role) {
        if self.current.map(|(r, _)| r) == Some(role) {
            return;
        }
        let i = Role::ALL
            .iter()
            .position(|&r| r == role)
            .expect("rôle connu");
        let found = self
            .scene
            .animations
            .iter()
            .position(|a| a.name == self.names[i]);
        self.current = found.map(|a| (role, a));
        self.frame = 0;
    }

    /// Avance d'une image : une image d'animation par pas de combat `[CRA]` (relevé dans
    /// `root_trace.log` : images consécutives de `NRM_STANCE` à des pas consécutifs).
    pub fn advance(&mut self) {
        let Some((role, a)) = self.current else {
            return;
        };
        let count = self.scene.animations[a].frames.len();
        self.frame = if role.loops() {
            (self.frame + 1) % count
        } else {
            (self.frame + 1).min(count - 1)
        };
    }

    /// Un pas de combat : même rôle → image suivante ; nouveau rôle → son animation, depuis
    /// l'image 0.
    pub fn step(&mut self, role: Role) {
        self.step_by(role, 1);
    }

    /// Comme [`Actor::step`], en avançant de `frames` images (0 : pose figée ; 5 : pivot à
    /// l'arrêt, relevé 21). Un nouveau rôle repart de sa première image.
    pub fn step_by(&mut self, role: Role, frames: usize) {
        if self.current.map(|(r, _)| r) == Some(role) {
            for _ in 0..frames {
                self.advance();
            }
        } else {
            self.play(role);
        }
    }

    /// Les matrices des os de l'image courante (`None` : pose de repos).
    pub fn pose(&self) -> Option<&[[f32; 16]]> {
        let (a, frame) = self.shown()?;
        Some(self.scene.animations[a].frames[frame].as_slice())
    }

    /// L'animation et l'image montrées : celles de la simulation, sinon celles du rôle.
    fn shown(&self) -> Option<(usize, usize)> {
        self.exact.or(self.current.map(|(_, a)| (a, self.frame)))
    }

    /// De combien remonter le Robo entier : la hauteur animée du bassin `y` devient
    /// `y × (bassin du corps au repos) / 5,1875`, et le jeu ajoute l'écart à la position du
    /// dessin (`0x020F4D80`–`0x020F4DD4`) `[CRA][CONFIRMÉ]`. Avant cela, `y` est multipliée
    /// par l'échelle du corps (`0x020F4D64`–`0x020F4D6C`) `[CRA]` (code lu, Phase 8).
    pub fn lift(&self) -> f32 {
        let Some((a, frame)) = self.shown() else {
            return 0.0;
        };
        let animation = &self.scene.animations[a];
        // Pas de correction pour une animation qui déplace elle-même le bassin (EXP-025). Le
        // jeu ne remonte pas non plus pendant une transformation (`S + 4` = 7) : pas encore
        // suivi ici (L2 : le dessin seul).
        if !animation.rescale_pelvis {
            return 0.0;
        }
        let y = animation.root_heights[frame] * self.scale;
        y * (self.scene.rest_root_height / REFERENCE_PELVIS - 1.0)
    }
}
