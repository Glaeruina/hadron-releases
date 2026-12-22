//! L'esprit de l'adversaire (Phase 10, sous-étape 10.4, palier 6) : le cerveau du jeu
//! (`hadron_sim::ai`) branché dans [`Training`], à la place de l'IA factice.
//!
//! Image : avant que les Robos ne bougent, à chaque tour, l'IA regarde l'arène (les repères et
//! leurs liaisons, pour chacun des deux Robos), prévoit les attaques chargées des deux, puis
//! pense : pendant le lancement, devant son canon ou dans son dé ; sortie, au combat. Ce
//! qu'elle décide devient la manette de l'adversaire.
//!
//! En vrai : `AiBrainsStep` (`0x02109618`), appelé par `CombatMain` à chaque tour avant les pas
//! des Robos : pour chaque cerveau, `AiFindNearAndEscapeWaypoints` et `AiScanWaypointStep`
//! (avec `AiArenaCheckWaypointLinks`), `AiPredictChargeHit` ; puis `AiBrainThinkStep` pour le
//! Robo 1 `[CRA][CONFIRMÉ EXP-061, EXP-062]`. Assemblé d'abord dans le juge (`ai_fight.rs`),
//! déplacé ici tel quel.

use hadron_fx::{Fx32, Vec3};

use super::{Fusion, Training};
use crate::Buttons;
use crate::ai::charge::{ChargeForecast, Rushing, Side};
use crate::ai::combat::Fighting;
use crate::ai::senses::{Body, Other};
use crate::ai::threats::{Arms, Here};
use crate::ai::waypoints::{MAX_WAYPOINTS, Scoring, Survey, Surveyor};
use crate::ai::{Brain, Profile, Situation};
use crate::charge::ChargeParams;
use crate::gun::Shooter;
use crate::rider::Rider;
use crate::soul::SoulState;
use crate::walk::{Mover, MoverParams};

/// L'esprit de l'adversaire, gardé d'un tour à l'autre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoeMind {
    /// Son cerveau (profil, lancement, combat).
    pub brain: Brain,
    /// Le relevé des repères de chaque cerveau (le nôtre, puis le sien).
    pub surveys: [Survey; 2],
    /// La prédiction de l'attaque chargée de chaque cerveau contre l'autre (la nôtre, puis la
    /// sienne : `+0x614` de chaque cerveau).
    pub forecasts: [ChargeForecast; 2],
    /// Les réglages de son attaque chargée (fiche du corps + 0x250), pour sa prédiction.
    pub charge: Option<ChargeParams>,
    /// Nos boutons du pas d'avant (`S + 0x20` de notre Robo), que son cerveau lit.
    pub our_held: Buttons,
    /// Ce qu'il a décidé au combat à ce tour : à terre, puis ses boutons et son toucher ;
    /// `None` : il n'a pas pensé au combat.
    pub thought: Option<(bool, (Buttons, bool))>,
    /// L'état du générateur juste après sa pensée (le jeu le relève au retour d'`AiBrainsStep`).
    pub rand_after: u32,
    /// La fiche de **notre** cerveau, s'il en a une (les démos de l'écran-titre : `dem001`,
    /// `dem003`) : il ne pense pas (seul le Robo 1 pense), mais relève les repères et prédit
    /// comme un cerveau doté d'une fiche (`AiBrainsStep`) `[CRA][code lu ; CONFIRMÉ EXP-068]`
    /// (démo 2 : les 10 tirages de la dispersion des balles de l'adversaire, à chaque tour).
    pub our_profile: Option<Profile>,
}

impl FoeMind {
    /// Un esprit neuf (`AiBrainsCreate`) : le cerveau du profil, les relevés vides.
    pub fn new(profile: Profile, charge: Option<ChargeParams>) -> Self {
        Self {
            brain: Brain::new(profile),
            surveys: [Survey::default(); 2],
            forecasts: [ChargeForecast::default(); 2],
            charge,
            our_held: Buttons::NONE,
            thought: None,
            rand_after: 0,
            our_profile: None,
        }
    }
}

/// Les deux Robos tels que l'arbitre du lancement les tient, pendant celui-ci.
#[derive(Clone, Copy, Debug)]
pub struct Seats<'a> {
    pub riders: &'a [Rider; 2],
    /// Le Robo `i` est déjà passé à [`Training`].
    pub released: [bool; 2],
    /// Il y est passé à ce tour même, avant la pensée (le tour charnière) : son centre est
    /// encore celui de son dé.
    pub fresh: [bool; 2],
}

impl Seats<'_> {
    fn held(self, i: usize) -> bool {
        !self.released[i]
    }

    /// Le centre de son corps tel que le cerveau le lit : celui de son dé tant qu'il y est ou
    /// qu'il vient d'en sortir à ce tour `[CRA][CONFIRMÉ EXP-062]` (tour charnière de `freHNG` :
    /// `S + 0x308` des deux Robos relevés).
    fn center(self, i: usize) -> Option<Vec3> {
        (self.held(i) || self.fresh[i]).then(|| self.riders[i].center)
    }
}

impl Training {
    /// Les centres des deux corps (`S + 0x308`) que lit le cerveau : celui du dé pendant le
    /// lancement ([`Seats::center`]), sinon celui du dernier pas ; avant le premier pas d'un
    /// combat sans lancement, le corps n'a jamais été posé : sa place `[CRA][CONFIRMÉ EXP-062]`
    /// (`arena_test_ai_combat.log` : `S + 0x308` = `S + 0x70` jusqu'au premier pas).
    fn mind_centers(&self, seats: Option<Seats>) -> Option<(Vec3, Vec3)> {
        let foe = self.foe.as_ref()?;
        let seat = |i: usize| seats.and_then(|s| s.center(i));
        let last = self.centers;
        let ours = seat(0)
            .or(last.map(|c| c.0))
            .unwrap_or(self.mover.walker.position);
        let theirs = seat(1)
            .or(last.map(|c| c.1))
            .unwrap_or(foe.mover.walker.position);
        Some((ours, theirs))
    }
}

impl Training {
    /// Un tour de l'esprit de l'adversaire (`AiBrainsStep`), avant les pas des Robos : les
    /// liaisons et le relevé des repères des deux cerveaux, les deux prédictions de l'attaque
    /// chargée, puis sa pensée. Sorti et rendu au combat (ou sans lancement), il se bat : sa
    /// décision devient sa manette ; sinon, `launch` dit où il en est du lancement. Rend ses
    /// boutons (ceux que l'arbitre lit dans son dé).
    pub fn mind_step(&mut self, seats: Option<Seats>, launch: Situation) -> Buttons {
        let Some(mut mind) = self.mind.take() else {
            return Buttons::NONE;
        };
        mind.thought = None;
        self.check_links(&mind.surveys);
        let mut rand = self.rand.clone();
        let profiles = [mind.our_profile, Some(mind.brain.profile)];
        self.survey(seats, profiles, &mut rand, &mut mind.surveys);
        if let Some(charge) = &mind.charge {
            self.predict(
                seats,
                1,
                profiles[1].as_ref(),
                charge,
                &mut mind.forecasts[1],
            );
        }
        if let Some(charge) = self.armament.as_ref().and_then(|a| a.charge) {
            self.predict(
                seats,
                0,
                profiles[0].as_ref(),
                &charge,
                &mut mind.forecasts[0],
            );
        }
        // Il se bat en situation de combat seulement : sorti et rendu au combat pendant un
        // lancement ; sans lancement, hors de l'ouverture.
        let fighting = matches!(launch, Situation::Fighting)
            && seats.is_none_or(|s| s.riders[1].aboard == 3 && s.released[1]);
        let pad = if fighting {
            let view = self.view(seats, &mind.surveys, mind.forecasts, mind.our_held);
            match view {
                Some(view) => {
                    let down = view.me.mover.down_flag;
                    let (pad, touch) = mind.brain.fight(view, &mut rand);
                    mind.thought = Some((down, (pad, touch)));
                    // Le repos remis à 0 sans route : la dernière note du mode 2 écrasée.
                    let route = &mut mind.brain.combat.route;
                    if std::mem::take(&mut route.score_clobbered) {
                        mind.surveys[1].scores[2][MAX_WAYPOINTS - 1] = 0;
                    }
                    if let Some(foe) = &mut self.foe {
                        foe.pad = foe.pad.read(pad);
                        foe.pad.touched = touch;
                        foe.scripted = Some(foe.pad);
                    }
                    pad
                }
                None => Buttons::NONE,
            }
        } else {
            mind.brain.think(launch, &mut rand)
        };
        mind.rand_after = rand.state();
        self.rand = rand;
        mind.our_held = self.pad.held;
        self.mind = Some(mind);
        pad
    }

    /// `AiArenaCheckWaypointLinks` au début de l'examen d'un repère par chaque cerveau : la
    /// ligne de ce repère, avec le bas de la bulle de son Robo, le nôtre d'abord.
    fn check_links(&mut self, surveys: &[Survey; 2]) {
        let (Some(foe), Some(terrain), Some(waypoints)) =
            (&self.foe, &self.terrain, &mut self.waypoints)
        else {
            return;
        };
        let bottom = |b: crate::slide::Bubble| b.lift - b.radius;
        let bottoms = [bottom(terrain.bubble), bottom(foe.params.terrain.bubble)];
        // Chaque ligne refaite est suivie des coupes du décor (rien ne lit les liaisons entre
        // les deux cerveaux : les couper une fois, après les deux lignes, revient au même).
        for (survey, bottom) in surveys.iter().zip(bottoms) {
            waypoints.check_links(survey.scan, bottom, &terrain.world);
        }
        if let Some(decor) = &self.arena.decor {
            waypoints.cut_by_decor(decor.frame);
        }
    }

    /// Le relevé des repères des deux cerveaux : chaque Robo à sa place (celle de l'arbitre
    /// tant qu'il est dans son dé), le bas de sa bulle, les repères tels que le dessin du tour
    /// d'avant les a laissés. Le nôtre d'abord (sans fiche), puis le sien, qui lit le nôtre.
    fn survey(
        &self,
        seats: Option<Seats>,
        [our_profile, his_profile]: [Option<Profile>; 2],
        rand: &mut crate::Rand,
        surveys: &mut [Survey; 2],
    ) {
        let (Some(foe), Some(terrain), Some(waypoints), Some(armament)) =
            (&self.foe, &self.terrain, &self.waypoints, &self.armament)
        else {
            return;
        };
        let place = |i: usize, fighting: Vec3| match seats {
            Some(s) if s.held(i) => s.riders[i].position,
            _ => fighting,
        };
        let positions = [
            place(0, self.mover.walker.position),
            place(1, foe.mover.walker.position),
        ];
        let bottom = |b: crate::slide::Bubble| b.lift - b.radius;
        let bottoms = [bottom(terrain.bubble), bottom(foe.params.terrain.bubble)];
        // Il note les repères face à notre pistolet ; la hauteur de son bassin est celle de sa
        // pose dans le dé tant qu'il y est.
        let root_height = match seats {
            Some(s) if s.held(1) => s.riders[1].pelvis.y,
            _ => self.foe_pelvis(),
        };
        let shooter = self.our_shooter(seats);
        // Un cerveau doté d'une fiche relève aussi l'évasion et l'autre sur le chemin.
        let me = |i: usize, thinks: bool| Surveyor {
            position: positions[i],
            bubble_bottom: bottoms[i],
            other: positions[1 - i],
            thinks,
        };
        let [ours, theirs] = surveys;
        // Le nôtre d'abord : avec une fiche, il note les repères face au pistolet de
        // l'adversaire, à la hauteur de notre bassin.
        // (Dans son dé, sa place serait celle du dé, comme pour l'adversaire. Sans effet :
        // notre Robo n'a de fiche que dans les démos `dem001` et `dem003`, qui s'ouvrent sans
        // lancement `[CRA][CONFIRMÉ EXP-068 : juges des démos]`.)
        let our_scoring = match (&our_profile, &foe.gun) {
            (Some(profile), Some(gun)) => Some(Scoring {
                profile,
                other: theirs,
                root_height: self.our_pelvis(),
                radius: foe.params.duel.target_radius,
                shooter: Shooter {
                    gun,
                    params: &foe.params.gun,
                    airborne: foe.mover.walker.flag == 2,
                    muzzle: foe.aim_points.map_or(Vec3::ZERO, |(muzzle, _)| muzzle),
                    own_center: self.mind_centers(seats).map_or(positions[1], |c| c.1),
                },
                rand: &mut *rand,
            }),
            _ => None,
        };
        let our_thinks = our_profile.is_some();
        ours.step(
            me(0, our_thinks),
            &waypoints.points,
            &terrain.world,
            our_scoring,
        );
        let Some(profile) = &his_profile else { return };
        let scoring = Scoring {
            profile,
            other: ours,
            root_height,
            radius: armament.duel.target_radius,
            shooter,
            rand,
        };
        theirs.step(
            me(1, true),
            &waypoints.points,
            &terrain.world,
            Some(scoring),
        );
    }

    /// `AiPredictChargeHit` : avec un profil, son attaque chargée contre nous (cerveau 1) ;
    /// sans, la nôtre contre lui (cerveau 0). Chaque Robo à la place de l'arbitre tant qu'il
    /// est dans son dé.
    fn predict(
        &self,
        seats: Option<Seats>,
        brain: usize,
        profile: Option<&Profile>,
        charge: &ChargeParams,
        forecast: &mut ChargeForecast,
    ) {
        let (Some(foe), Some(terrain), Some(armament)) = (&self.foe, &self.terrain, &self.armament)
        else {
            return;
        };
        let side =
            |i: usize, mover: &Mover, center: Option<Vec3>, params: &MoverParams, touch: Fx32| {
                match seats {
                    Some(s) if s.held(i) => Side {
                        position: s.riders[i].position,
                        velocity: Vec3::ZERO,
                        center: s.riders[i].center,
                        rushing: None,
                        bubble_radius: params.bubble_radius,
                        max_speed: params.walk.max_speed,
                        touch_radius: touch,
                    },
                    _ => Side {
                        position: mover.walker.position,
                        velocity: mover.walker.velocity,
                        center: center.unwrap_or(mover.walker.position),
                        rushing: mover.charging.map(|c| Rushing {
                            phase: c.phase,
                            left: c.left,
                            heading: c.heading,
                        }),
                        bubble_radius: params.bubble_radius,
                        max_speed: params.walk.max_speed,
                        touch_radius: touch,
                    },
                }
            };
        let centers = self.mind_centers(seats);
        let him = side(
            1,
            &foe.mover,
            centers.map(|c| c.1),
            &foe.params.mover,
            armament.duel.target_radius,
        );
        let us = side(
            0,
            &self.mover,
            centers.map(|c| c.0),
            &self.params,
            foe.params.duel.target_radius,
        );
        let (me, other) = if brain == 1 { (him, us) } else { (us, him) };
        let factor = profile.map(|p| Fx32::from_raw(p.charge_reach_factor));
        forecast.predict(me, charge, other, factor, &terrain.world);
    }

    /// Notre Robo, tireur : son drapeau et son centre sont ceux du dé tant qu'il y est ; son
    /// canon vaut 0 avant le combat (le pistolet n'a pas encore été posé).
    fn our_shooter(&self, seats: Option<Seats>) -> Shooter<'_> {
        let armament = self.armament.as_ref().expect("armement");
        let (airborne, own_center) = match seats {
            Some(s) if s.held(0) => (s.riders[0].ground_flag == 2, s.riders[0].center),
            _ => (
                self.mover.walker.flag == 2,
                self.mind_centers(seats)
                    .map_or(Vec3::ZERO, |(ours, _)| ours),
            ),
        };
        Shooter {
            gun: &armament.gun,
            params: &armament.params,
            airborne,
            muzzle: self.computed_aim.map_or(Vec3::ZERO, |a| a.muzzle),
            own_center,
        }
    }

    /// La hauteur de notre bassin (`S + 0x318`), comme [`Training::foe_pelvis`].
    fn our_pelvis(&self) -> Fx32 {
        match self.fusion.as_ref().and_then(|f| f.stage) {
            Some(stage) if stage.shown.is_some() => Fx32::from_raw(stage.shown_pelvis),
            _ => self
                .poser
                .as_ref()
                .and_then(|poser| poser.pelvis_height(&self.animator))
                .unwrap_or(Fx32::ZERO),
        }
    }

    /// La hauteur de son bassin (`S + 0x318`), rangée par son dernier dessin : celui du théâtre
    /// de la Fusion pure tant qu'il y est dessiné, sinon sa pose de combat.
    fn foe_pelvis(&self) -> Fx32 {
        let Some(foe) = &self.foe else {
            return Fx32::ZERO;
        };
        match foe.fusion.as_ref().and_then(|f| f.stage) {
            Some(stage) if stage.shown.is_some() => Fx32::from_raw(stage.shown_pelvis),
            _ => foe
                .params
                .poser
                .pelvis_height(&foe.animator)
                .unwrap_or(Fx32::ZERO),
        }
    }

    /// Le centre de sa bulle comme le calcule `GetBubble` avec `S + 1` : en l'air (2), monté de
    /// la hauteur de son bassin × `body + 0x232` (8.8), sinon de la hauteur habituelle.
    fn foe_bubble_center(&self) -> Vec3 {
        let Some(foe) = &self.foe else {
            return Vec3::ZERO;
        };
        let bubble = foe.params.terrain.bubble;
        let lift = if foe.mover.walker.flag == 2 {
            let root = self.foe_pelvis();
            Fx32::from_raw(i32::from(bubble.lift_factor).wrapping_mul(root.raw()) >> 8)
        } else {
            bubble.lift
        };
        let p = foe.mover.walker.position;
        Vec3::new(p.x, p.y + lift, p.z)
    }

    /// Les secondes de combat que lit son cerveau (`AiBrainThinkStep`, 8ᵉ argument) :
    /// `|Match.time_limit − Hud.clock / 30|`, que `CombatMain` calcule après chaque pas, donc
    /// celles du tour d'avant `[CRA][code lu]`. La pendule `Hud + 0x7C` gagne 1 après chaque pas
    /// de combat de la phase 5, plafonnée à 999 s (`0x7512`) : nos [`Training::fight_steps`]
    /// `[CRA][CONFIRMÉ EXP-041]` ; sans limite de temps (le vrai combat), la limite vaut 0 ; avec
    /// (la démo, EXP-068), la pendule décompte ([`Training::hud_clock`]). La division tronque
    /// vers 0, comme `Div32Signed`.
    fn elapsed_seconds(&self) -> i32 {
        (self.time_limit as i32 - self.hud_clock() / 30).abs()
    }

    /// Ce que voit son cerveau au combat, au début du tour (les centres et les états de la fin
    /// du pas précédent) ; `None` : rien à regarder.
    fn view<'a>(
        &'a self,
        seats: Option<Seats>,
        surveys: &'a [Survey; 2],
        [our_forecast, his_forecast]: [ChargeForecast; 2],
        our_held: Buttons,
    ) -> Option<Fighting<'a>> {
        let foe = self.foe.as_ref()?;
        let (ours, theirs) = self.mind_centers(seats)?;
        let (terrain, armament) = (self.terrain.as_ref()?, self.armament.as_ref()?);
        let boosted =
            |fusion: Option<&Fusion>| fusion.is_some_and(|f| f.soul.state == SoulState::Boosted);
        let me = Body {
            mover: &foe.mover,
            center: theirs,
            accel: foe.params.mover.walk.accel,
            steady: foe.params.react.steady,
            boosted: boosted(foe.fusion.as_ref()),
            airdash: &foe.params.mover.airdash,
            // Sa croix est lue avec l'angle de sa caméra (`FoeTurn::camera`).
            camera: self.foe_camera.angle,
        };
        let other = Other {
            mover: &self.mover,
            center: ours,
            guard: self.health.guard,
            boosted: boosted(self.fusion.as_ref()),
            charge: armament.charge.as_ref(),
            held: our_held,
            accel: self.params.walk.accel,
            max_speed: self.params.walk.max_speed,
            wear: self.health.wear,
            endurance: self.react.map_or(0, |r| r.endurance),
        };
        let here = Here {
            center: theirs,
            radius: armament.duel.push_radii.1,
            jump_pushes: i32::from(foe.params.mover.jump.extra_pushes),
        };
        let arms = [
            Arms {
                mine: true,
                bomb: foe.bomb.as_ref().map(|b| (&b.bomb, &b.params)),
                pod: foe.pod.as_ref().map(|p| (&p.pod, &p.params)),
            },
            Arms {
                mine: false,
                bomb: armament.bomb.as_ref().map(|b| (&b.bomb, &b.params)),
                pod: armament.pod.as_ref().map(|p| (&p.pod, &p.params)),
            },
        ];
        Some(Fighting {
            me,
            other,
            world: &terrain.world,
            here,
            arms,
            other_gun: self.our_shooter(seats),
            hit_radius: armament.duel.target_radius,
            other_radius: foe.params.duel.target_radius,
            gun: foe.gun.as_ref().map(|gun| Shooter {
                gun,
                params: &foe.params.gun,
                airborne: foe.mover.walker.flag == 2,
                muzzle: Vec3::ZERO,
                own_center: theirs,
            }),
            guard: foe.health.guard,
            soul_ready: foe.fusion.as_ref().is_some_and(|f| f.soul.is_ready()),
            hp: [foe.health.hp, self.health.hp],
            elapsed: self.elapsed_seconds(),
            mover_params: &foe.params.mover,
            other_charge: our_forecast,
            charge: his_forecast,
            survey: &surveys[1],
            other_survey: &surveys[0],
            waypoints: self.waypoints.as_ref()?,
            bubble_center: self.foe_bubble_center(),
            bubble_bottom: foe.params.terrain.bubble.lift - foe.params.terrain.bubble.radius,
            other_closed: self.mailbox.open == 0,
        })
    }
}
