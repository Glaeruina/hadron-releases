//! Les films : rejouer un relevé fait dans BizHawk (validation de la Phase 5, jalon M2). Venu
//! du client au palier 2 de l'intermède « ménage et optimisation » (2026-11-22) ; la recette
//! du client pour en faire un combat est `hadron_client::film::film_training`.
//!
//! Image : un relevé BizHawk est un **film tourné** dans le vrai jeu. On en garde la bande
//! son des touches (ce que le jeu a lu sur la manette) et les déplacements de l'adversaire
//! (un acteur qu'on ne simule pas encore). Le client rejoue ces touches dans **sa** propre
//! simulation : si notre Robo et la caméra refont le même parcours que dans BizHawk, côte à
//! côte, c'est gagné (L2), et le test `tests/film.rs` le mesure au bit près.
//!
//! Format lu : les lignes `C` (entrée d'`UpdateCamera`) et `K` (lecture de la manette) de
//! `walk_trace.lua` et de ses variantes, ou de `select_trace.lua` (qui ajoute l'appelant
//! après le mode). Seulement l'**arène de test** : le film commence au premier pas de notre
//! caméra en mode 4, quand notre Robo vient d'apparaître, immobile.

use hadron_fx::{Angle, Fx32, Vec3};
use hadron_sim::animation::Animator;
use hadron_sim::bout::{Bout, Turn};
use hadron_sim::camera::{Camera, CameraView};
use hadron_sim::gun::Aim;
use hadron_sim::react::{Down, Health, Reaction, Timer};
use hadron_sim::vertical::Vertical;
use hadron_sim::walk::{Mover, MoverParams, Walker};
use hadron_sim::{Buttons, Pad};

use hadron_sim::training::{Foe, FoeParams, Training};

/// Le nombre de champs d'une ligne `X` au format de `walk_trace.lua` (EXP-017) ; ceux
/// d'`anim_film.lua` et de ses descendants en ont 35 à 39.
const WALK_TRACE_X_FIELDS: usize = 48;

/// Un pas du film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilmStep {
    /// L'image de l'émulateur où le pas commence (`emu.framecount()` de sa ligne `C`) : de
    /// quoi retrouver les captures d'écran de BizHawk prises pendant ce pas (Phase 9).
    pub frame: u32,
    /// La position de l'adversaire au début du pas (celle que la caméra cadre).
    pub target: Vec3,
    /// Les lectures de la manette faites après ce pas, avant le suivant (une en général ;
    /// aucune si le jeu a pris du retard, H-029).
    pub reads: Vec<Buttons>,
    /// Pour chaque lecture : le 3ᵉ mot de la manette (le stylet vient de toucher l'écran,
    /// EXP-032) ; vide pour les relevés qui ne le notent pas.
    pub touches: Vec<bool>,
    /// Pour chaque lecture : l'image de l'émulateur de sa ligne `K` (EXP-051 : les tours de la
    /// scène de la Fusion pure, joués entre deux lectures, se retrouvent par elle).
    pub read_frames: Vec<u32>,
    /// La ligne de vue du jeu à ce pas (`S + 0`, lignes `S` de `watch_film.lua`), quand le
    /// relevé la note : notre arène n'a pas encore d'obstacles pour la calculer (Phase 6).
    pub sees: Option<bool>,
    /// Les points de visée du pistolet à ce pas (canon, cible, centre de notre corps), quand
    /// le relevé les note (lignes `I` de `shot_film.lua`). Le client les calcule aussi depuis
    /// les os animés (EXP-019 ; centre de l'adversaire simulé : `Foe::center`) ; ceux du
    /// film les remplacent, sauf si on les efface (copies « sans souffleur » des tests).
    pub aim: Option<Aim>,
    /// Notre caméra dans le jeu au début du pas (fiche de la ligne `C`, vue d'après le mode
    /// passé : 5 = REAR) ; pour comparer celle du client.
    pub camera: Camera,
    /// La manette que le relevé a écrite dans l'adversaire pendant ce pas (lignes `k`) ;
    /// `None` : IA muette (manette vide).
    pub foe_pad: Option<Pad>,
    /// L'état du générateur du combat à l'entrée de notre `UpdateGun` de ce pas (champ 2 des
    /// lignes `I`). L'IA de l'adversaire, même muette, y tire un nombre sur 100 par pas tant
    /// qu'elle n'est pas sonnée (`0x021049E0`, EXP-026, relevé 6) : non simulée (Phase 10), elle
    /// est remplacée par cet état, posé au début du pas (notre `UpdateRobo` ne tire rien).
    pub rand: Option<u32>,
    /// Le point de départ de notre bombe à ce pas (`bombe + 0x3C` à l'entrée d'`UpdateBomb`,
    /// lignes `J` de `pickup_film.lua`, EXP-028) : posé hors de la bombe, d'après la pose du
    /// Robo `[CRA][CONFIRMÉ EXP-028]` ; calculé depuis la pose par `hadron_sim::pose`
    /// (`bomb_start`, case 30), jugé par `dice_pose` et `ai_fight`.
    pub bomb_start: Option<Vec3>,
}

/// Un film : le départ, puis les pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Film {
    /// La caméra du jeu au début du premier pas (lue une seule fois).
    pub camera: Camera,
    /// Notre Robo au départ (immobile).
    pub ours: Vec3,
    /// Les deux dernières lectures de la manette avant le premier pas : la toute dernière
    /// sert au premier pas, l'avant-dernière dit ce qui y est « tout juste appuyé ».
    pub reads_before: [Buttons; 2],
    pub steps: Vec<FilmStep>,
    /// Pour chaque pas, notre Robo **dans le jeu** au début du pas (pour mesurer l'écart).
    pub game_ours: Vec<Vec3>,
    /// Le chef d'orchestre de notre Robo au début du premier pas, quand le film le note
    /// (lignes `X` d'`anim_film.lua` : état, horloge, regard, virage, orientation).
    pub animator: Option<Animator>,
    /// Le drapeau sol / air de notre Robo (`u8 S + 1`) au début du premier pas, quand le film
    /// le note (lignes `X`). `SP_12` part « en l'air » posé au sol : sa bulle de collision
    /// s'enfonce sous ses pieds, et il rebondit d'un pas sur l'autre (EXP-025).
    pub flag: Option<u8>,
    /// L'intensité d'atterrissage en attente (`S + 0x38`) au début du premier pas, quand le
    /// film la note (lignes `X`, 39 champs et plus) : un Robo qui vient de se poser joue sa
    /// reprise au premier pas (EXP-025, `SP_12`).
    pub landed: Option<i32>,
    /// L'adversaire au début du premier pas, quand le film le note (première ligne `R` de
    /// `react_film.lua`, IA muette) : il est alors **simulé** par le client ([`Film::foe`]).
    pub foe: Option<FoeStart>,
    /// L'image de l'objet d'animation de chaque état au départ du film (ligne `A`,
    /// `pickup_film.lua`, EXP-037) : le jeu garde un objet par état, et un dessin figé
    /// (`S + 0x6C`) repose l'image de **cet** objet ; au départ, la garde vaut déjà 16 images,
    /// héritées de la préparation de l'arène (`BB_01`, `BB_03` : fin d'airdash figée avant
    /// d'avoir rejoué la garde). Vide si le film ne le note pas.
    pub anim_frames: std::collections::BTreeMap<i32, i32>,
    /// L'arbitre au départ du film (EXP-023) : celui du garage (« pas de KO »), sauf si le
    /// relevé note le drapeau baissé (`#;drapeau KO baissé`, `ko_film.lua`) ; son compteur de
    /// boucle = celui du premier tour du KO (ligne `Q`) moins les pas commencés avant (0 sans
    /// KO : sa parité ne sert qu'au ralenti).
    pub bout: Bout,
}

/// L'adversaire tel que le jeu le note à l'entrée de son `UpdateRobo` (ligne `R`, format de
/// `react_probe.lua`) : son `Mover`, sa santé, son chef d'orchestre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoeStart {
    pub mover: Mover,
    pub health: Health,
    pub animator: Animator,
}

impl FoeStart {
    /// Lit les champs d'une ligne `R` après « R;image;qui ». `None` : état de réaction que le
    /// client ne sait pas reprendre (variante 11).
    pub fn parse(g: &[&str]) -> Option<Self> {
        let n = |k: usize| g.get(k)?.parse::<i64>().ok().map(|v| v as i32);
        let vec = |k: usize| Some(Vec3::from_raw([n(k)?, n(k + 1)?, n(k + 2)?]));
        let byte = |k: usize| n(k).map(|v| v as u8);
        let (flag, state) = (byte(1)?, byte(4)? as i8);
        let timer = Timer {
            left: n(14)? as i16,
            total: n(13)? as i16,
        };
        let reaction = match state {
            9 => Some(Reaction::Flinch(timer)),
            10 => Some(Reaction::Down(Down {
                timer,
                stopped: byte(8)? != 0,
                long: false,
            })),
            12 => Some(Reaction::GetUp(timer)),
            11 => return None,
            _ => None,
        };
        let (lag, total) = if reaction.is_some() {
            (0, 0)
        } else {
            (timer.left, timer.total)
        };
        let (position, velocity) = (vec(24)?, vec(27)?);
        let landed = n(46)?;
        let mover = Mover {
            walker: Walker {
                position,
                velocity,
                direction: vec(30)?,
                speed: Fx32::from_raw(n(23)?),
                flag,
                ground: vec(47)?,
            },
            vertical: Vertical {
                y: position.y,
                vy: velocity.y,
                airborne: flag == 2,
                pushes_left: 0,
                landed: (landed != 0).then_some(Fx32::from_raw(landed)),
                landing_lag: lag,
                landing_total: total,
                recovering: lag > 0,
                lag_bonus: n(15)? as i16,
            },
            airdashes: byte(3)? as i8,
            airdash: None,
            orientation: Vec3::ZERO,
            shooting: None,
            bombing: None,
            podding: None,
            pausing: None,
            charging: None,
            halted_speed: None,
            cut_recovery: None,
            cut: Default::default(),
            down_flag: false,
            closed_flag: false,
            charge_flag: false,
            rush_flag: false,
            show_flags: 0,
            soiling: Default::default(),
            sounds: Default::default(),
            reaction,
            wall: vec(33)?,
            blind_look: None,
            surface: hadron_sim::walk::Surface::default(),
        };
        let health = Health {
            hp: n(18)?,
            wear: n(16)? as i16,
            guard: byte(9)? as i8,
            from_front: byte(7)? != 0,
            downs: n(20)?,
            mash: Buttons::from_bits(n(62)? as u16),
            shake: n(22)?,
            combo: Default::default(),
        };
        let rotation: Vec<i32> = (36..45).map(n).collect::<Option<_>>()?;
        let animator = Animator {
            state: n(19)?,
            clock: n(21)?,
            playing: n(61)?,
            look: vec(58)?,
            turn: byte(10)? as i8,
            rotation: rotation.try_into().ok()?,
            restarted: false,
            footstep: false,
        };
        Some(Self {
            mover,
            health,
            animator,
        })
    }
}

/// Ce qui empêche de lire un film.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FilmError {
    #[error("ligne {line} : {what}")]
    Bad { line: usize, what: String },
    #[error("aucun pas de notre caméra en mode 4 : ce n'est pas un relevé de l'arène de test ?")]
    NoStart,
}

/// Notre caméra dans un relevé : à chaque pas, le jeu appelle la nôtre en premier
/// (`0x020E8E64`), puis celle de l'adversaire. Mais un film peut commencer **entre** ces deux
/// appels : sa toute première ligne `C` est alors celle de l'adversaire (EXP-037, balayage :
/// `gun_gun055`, enregistrement parti une image plus tard, Robos intervertis au rejeu). On
/// prend donc la première de la première image qui a **deux** lignes `C` ; à défaut, la
/// première ligne `C`.
pub fn our_camera(text: &str) -> Option<&str> {
    let mut first: Option<&str> = None;
    let mut previous: Option<(&str, &str)> = None;
    for line in text.lines().filter(|l| l.starts_with("C;")) {
        let mut f = line.split(';').skip(1);
        let (Some(frame), Some(cam)) = (f.next(), f.next()) else {
            continue;
        };
        first.get_or_insert(cam);
        if let Some((frame_before, cam_before)) = previous
            && frame_before == frame
            && cam_before != cam
        {
            return Some(cam_before);
        }
        previous = Some((frame, cam));
    }
    first
}

impl Film {
    /// Lit un relevé. Notre caméra : [`our_camera`].
    pub fn parse(text: &str) -> Result<Self, FilmError> {
        let mut our_cam: Option<&str> = our_camera(text);
        let mut reads_before = [Buttons::NONE; 2];
        let mut start: Option<(Camera, Vec3)> = None;
        let mut steps: Vec<FilmStep> = Vec::new();
        let mut game_ours = Vec::new();
        let mut animator: Option<Animator> = None;
        let mut flag: Option<u8> = None;
        let mut landed: Option<i32> = None;
        let mut foe: Option<FoeStart> = None;
        let mut ko_allowed = false;
        let mut first_ko: Option<(u32, usize)> = None;
        let mut anim_frames = std::collections::BTreeMap::new();
        for (i, line) in text.lines().enumerate() {
            let bad = |what: &str| FilmError::Bad {
                line: i + 1,
                what: what.to_string(),
            };
            let f: Vec<&str> = line.split(';').collect();
            let num = |s: &str| -> Result<i32, FilmError> {
                s.parse::<i64>()
                    .map(|v| v as i32)
                    .map_err(|_| bad(&format!("nombre attendu, lu « {s} »")))
            };
            match f[0] {
                // EXP-037 : l'image de l'objet d'animation de chaque état au départ
                // (`A;image;état 0;état 1;…`, « - » pour un objet absent).
                "A" if f.len() >= 3 => {
                    for (state, value) in f[2..].iter().enumerate() {
                        if *value != "-" {
                            anim_frames.insert(state as i32, num(value)?);
                        }
                    }
                }
                // EXP-023 : le drapeau « pas de KO » baissé, et le premier tour du KO (le
                // compteur de boucle ; `steps.len()` = les pas déjà commencés). Les lignes `Q`
                // ne comptent que dans un film du KO (`push_film.lua` en a d'autres).
                "#" if f.get(1) == Some(&"drapeau KO baissé") => ko_allowed = true,
                "Q" if ko_allowed && f.len() == 4 && first_ko.is_none() => {
                    first_ko = Some((num(f[3])? as u32, steps.len()));
                }
                // La ligne de vue est notée à l'entrée d'`UpdateRobo`, après la caméra du même
                // pas : elle va avec le dernier pas commencé.
                "S" if f.len() >= 3 => {
                    if let Some(step) = steps.last_mut() {
                        step.sees = Some(num(f[2])? != 0);
                    }
                }
                // L'entrée d'`UpdateGun` vient après notre caméra du même pas : canon (champs
                // 19 à 21), cible (22 à 24), centre de notre corps (25 à 27).
                "I" if f.len() >= 28 => {
                    let point = |at: usize| -> Result<Vec3, FilmError> {
                        Ok(Vec3::from_raw([
                            num(f[at])?,
                            num(f[at + 1])?,
                            num(f[at + 2])?,
                        ]))
                    };
                    let aim = Aim {
                        muzzle: point(19)?,
                        target: point(22)?,
                        own_center: point(25)?,
                    };
                    if let Some(step) = steps.last_mut() {
                        step.aim = Some(aim);
                        step.rand = Some(num(f[2])? as u32);
                    }
                }
                // L'entrée d'`UpdateBomb` (EXP-028) : l'objet entier ; son point de départ est
                // au mot 15 (`+0x3C`).
                "J" if f.len() >= 2 + 0x5FC / 4 => {
                    if let Some(step) = steps.last_mut() {
                        step.bomb_start =
                            Some(Vec3::from_raw([num(f[17])?, num(f[18])?, num(f[19])?]));
                    }
                }
                // L'entrée d'`UpdateRobo` du premier pas, au format plus ancien de
                // `walk_trace.lua` (48 champs : `walk_trace`, `jump_trace`, `real_trace`…) : les
                // deux formats ne partagent que le début, jusqu'au drapeau `S + 1` (champ 14) ;
                // on ne garde que lui. Lu comme le format d'`anim_film.lua`, le champ 38 passait
                // pour une intensité d'atterrissage (11 316) et figeait notre Robo dans une
                // reprise (palier 0 de la sous-étape 5 : `real_trace` bouge dès le 1ᵉʳ pas).
                "X" if f.len() == WALK_TRACE_X_FIELDS && steps.len() == 1 && flag.is_none() => {
                    flag = Some(num(f[14])? as u8);
                }
                // L'entrée d'`UpdateRobo` du premier pas, au format d'`anim_film.lua` : l'état
                // du chef d'orchestre au départ du film.
                "X" if (35..WALK_TRACE_X_FIELDS).contains(&f.len())
                    && steps.len() == 1
                    && animator.is_none() =>
                {
                    let state = num(f[15])?;
                    let rotation: Vec<i32> =
                        f[25..34].iter().map(|w| num(w)).collect::<Result<_, _>>()?;
                    flag = Some(num(f[14])? as u8);
                    if f.len() >= 39 {
                        landed = Some(num(f[38])?);
                    }
                    animator = Some(Animator {
                        state,
                        clock: num(f[19])?,
                        playing: state,
                        look: Vec3::from_raw([num(f[20])?, num(f[21])?, num(f[22])?]),
                        turn: num(f[23])? as i8,
                        rotation: rotation.try_into().expect("9 nombres"),
                        restarted: false,
                        footstep: false,
                    });
                }
                // L'adversaire à l'entrée de son `UpdateRobo` du premier pas (après notre pistolet).
                "R" if f.len() >= 66 && f[2] == "2" && steps.len() == 1 && foe.is_none() => {
                    foe =
                        Some(FoeStart::parse(&f[3..]).ok_or_else(|| bad("adversaire illisible"))?);
                }
                // La manette écrite dans l'adversaire à l'entrée de son `UpdateRobo` de ce pas
                // (`k;image;appuyées;relâchées;tenues`, EXP-026, relevé 5).
                "k" if f.len() >= 5 => {
                    if let Some(step) = steps.last_mut() {
                        let buttons = |s: &str| -> Result<Buttons, FilmError> {
                            Ok(Buttons::from_bits(num(s)? as u16))
                        };
                        step.foe_pad = Some(Pad {
                            pressed: buttons(f[2])?,
                            released: buttons(f[3])?,
                            held: buttons(f[4])?,
                            ..Pad::default()
                        });
                    }
                }
                "K" if f.len() >= 3 => {
                    let held = Buttons::from_bits(num(f[2])? as u16);
                    // Le 3ᵉ mot de la manette (EXP-032, `pickup_film.lua`), s'il est noté.
                    let touch = match f.get(3) {
                        Some(v) => num(v)? != 0,
                        None => false,
                    };
                    match steps.last_mut() {
                        Some(step) => {
                            step.reads.push(held);
                            step.touches.push(touch);
                            step.read_frames.push(num(f[1])? as u32);
                        }
                        None => reads_before = [reads_before[1], held],
                    }
                }
                "C" if f.len() >= 52 => {
                    let cam = *our_cam.get_or_insert(f[2]);
                    if f[2] != cam {
                        continue;
                    }
                    // `select_trace.lua` ajoute l'appelant après le mode : un champ de plus.
                    let first = if f.len() >= 53 { 7 } else { 6 };
                    let vec = |at: usize| -> Result<Vec3, FilmError> {
                        Ok(Vec3::from_raw([
                            num(f[at])?,
                            num(f[at + 1])?,
                            num(f[at + 2])?,
                        ]))
                    };
                    let (a, b) = (vec(first)?, vec(first + 4)?);
                    // Le film commence au premier pas de la caméra du combat : mode 4, ou 6 dans
                    // un combat de rue (même calcul, EXP-036 ; films d'autres arènes, EXP-038).
                    if start.is_none() && f[3] != "4" && f[3] != "6" {
                        continue;
                    }
                    let words = f[first + 8..first + 8 + 38]
                        .iter()
                        .map(|w| num(w))
                        .collect::<Result<Vec<_>, _>>()?;
                    let view = if f[3] == "5" {
                        CameraView::Rear
                    } else {
                        CameraView::Overhead
                    };
                    let camera = camera_from(&words, view);
                    if start.is_none() {
                        start = Some((camera, a));
                    }
                    steps.push(FilmStep {
                        frame: num(f[1])? as u32,
                        target: b,
                        reads: Vec::new(),
                        touches: Vec::new(),
                        read_frames: Vec::new(),
                        sees: None,
                        aim: None,
                        camera,
                        foe_pad: None,
                        rand: None,
                        bomb_start: None,
                    });
                    game_ours.push(a);
                }
                _ => {}
            }
        }
        let (camera, ours) = start.ok_or(FilmError::NoStart)?;
        let loop_ticks = first_ko.map_or(0, |(counter, started)| {
            counter.wrapping_sub(u32::try_from(started).unwrap_or(0))
        });
        Ok(Self {
            camera,
            ours,
            reads_before,
            steps,
            game_ours,
            animator,
            flag,
            landed,
            foe,
            anim_frames,
            bout: Bout::new(!ko_allowed, loop_ticks),
        })
    }

    /// L'adversaire simulé au départ du film, avec ses réglages (`None` : le film pose
    /// l'adversaire lui-même, pas après pas). Sans arme ni IA : dans le jeu, son IA est muette.
    pub fn foe(&self, params: FoeParams) -> Option<Foe> {
        self.foe.map(|start| {
            Foe {
                mover: start.mover,
                health: start.health,
                animator: start.animator,
                ..Foe::new(params)
            }
            .posed()
        })
    }

    /// L'arène de test au départ du film, avec les réglages `params` de notre Robo.
    pub fn start(&self, params: MoverParams) -> Training {
        let mut training = Training::new(params);
        training.camera = self.camera;
        training.foe_camera = self.camera;
        training.mover.walker.position = self.ours;
        // La hauteur aussi : un film peut commencer ailleurs que sur le sol (sur la caisse).
        training.mover.vertical.y = self.ours.y;
        training.target = self.steps.first().map_or(training.target, |s| s.target);
        if let Some(animator) = self.animator {
            training.animator = animator;
        }
        // Les objets d'animation tels que le film les a trouvés (EXP-037).
        training.state_frames = self.anim_frames.clone();
        if let Some(flag) = self.flag {
            training.mover.walker.flag = flag;
            training.mover.vertical.airborne = flag == 2;
        }
        if let Some(intensity) = self.landed.filter(|&i| i > 0) {
            training.mover.vertical.landed = Some(Fx32::from_raw(intensity));
        }
        training.bout = self.bout;
        for held in self.reads_before {
            training.read_pad(held);
        }
        training
    }

    /// Joue le pas `i` : l'adversaire se place, le pas, puis les lectures de la manette.
    /// Pendant le ralenti du KO, joue aussi les tours sans pas qui le suivent.
    pub fn play(&self, i: usize, training: &mut Training) {
        self.play_step(i, training);
        while training.bout.turn() == Turn::KoDisplay {
            training.tick();
        }
        self.read_pads(i, training, |_, _| {});
    }

    /// Un seul tour de boucle, pour suivre le rythme du jeu (un tour par créneau de la
    /// cadence, client côte à côte avec BizHawk) : un tour sans pas (ralenti du KO) ne fait
    /// pas avancer le film ; sinon, le pas `i`. Rend `true` si le pas `i` a été joué.
    pub fn play_tick(&self, i: usize, training: &mut Training) -> bool {
        self.play_tick_observed(i, training, |_, _| {})
    }

    /// Comme [`Film::play_tick`], en appelant `each_turn(training, image)` après chaque tour
    /// joué qui a un dessin à lui : celui du pas `i` (`image` = celle du pas), puis chaque tour
    /// de la scène de la Fusion pure joué entre deux lectures (`image` = celle de la lecture
    /// qui le suit, moins 1, comme celle d'un pas) (EXP-051).
    pub fn play_tick_observed(
        &self,
        i: usize,
        training: &mut Training,
        mut each_turn: impl FnMut(&Training, u32),
    ) -> bool {
        if training.bout.turn() == Turn::KoDisplay {
            training.tick();
            return false;
        }
        self.play_step(i, training);
        each_turn(training, self.steps[i].frame);
        self.read_pads(i, training, each_turn);
        true
    }

    /// Le tour qui porte le pas `i` : l'adversaire se place, les points de visée, le tour.
    fn play_step(&self, i: usize, training: &mut Training) {
        let step = &self.steps[i];
        // Un adversaire simulé se déplace lui-même, avec la manette que le relevé lui a donnée.
        match &mut training.foe {
            Some(foe) => foe.scripted = step.foe_pad,
            None => training.target = step.target,
        }
        training.aim = step.aim;
        training.bomb_start = step.bomb_start;
        // Les tirages de l'IA de l'adversaire (non simulée) : l'état du jeu à ce pas.
        if let Some(state) = step.rand {
            training.rand = hadron_sim::Rand::from_seed(state);
        }
        // Le centre de l'adversaire à la fin du pas : le point visé du pas suivant (EXP-021).
        training.foe_center = self
            .steps
            .get(i + 1)
            .and_then(|next| next.aim)
            .map(|aim| aim.target);
        // Le tour qui porte ce pas (les tours sans pas du ralenti n'ont pas de ligne `C` dans
        // le relevé, EXP-023 : ils sont joués à part).
        training.tick();
    }

    /// Les lectures de la manette notées pendant le pas `i`. Pendant la scène de la Fusion
    /// pure, notre caméra ne fait plus de pas (aucune ligne `C`) : les lectures des tours de
    /// scène s'ajoutent à celles du dernier pas, et chacune après la première suit un tour
    /// de scène (EXP-032, relevé 6).
    fn read_pads(
        &self,
        i: usize,
        training: &mut Training,
        mut each_scene_turn: impl FnMut(&Training, u32),
    ) {
        let step = &self.steps[i];
        for (k, &held) in step.reads.iter().enumerate() {
            if k > 0 && training.bout.turn() == Turn::Scene {
                training.tick();
                let frame = step.read_frames.get(k).map_or(step.frame, |f| f - 1);
                each_scene_turn(training, frame);
            }
            let touching = step.touches.get(k).copied().unwrap_or(false);
            training.read_input(held, touching);
        }
    }
}

/// La caméra d'une fiche du jeu (38 mots), dans la vue `view`.
fn camera_from(w: &[i32], view: CameraView) -> Camera {
    let half = |offset: usize| (w[offset / 4] as u32 >> (8 * (offset % 4))) as u16;
    let vec = |offset: usize| Vec3::from_raw([w[offset / 4], w[offset / 4 + 1], w[offset / 4 + 2]]);
    Camera {
        eye: vec(0x14),
        target: vec(0x20),
        pitch: Angle::from_raw(half(0x78)),
        angle: Angle::from_raw(half(0x72)),
        yaw: Angle::from_raw(half(0x76)),
        yaw_speed: half(0x88) as i16,
        distance: Fx32::from_raw(w[0x6C / 4]),
        view,
        fade: Fx32::from_raw(w[0x90 / 4]),
        clock: Fx32::from_raw(w[0x8C / 4]),
    }
}
