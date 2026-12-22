//! La réaction contre le jeu (EXP-022, relevé 1, `tools/bizhawk-lua/react_probe.lua`).
//!
//! Pour chaque coup que l'adversaire (`SP_05`) prend debout, on le remet dans l'état noté à
//! l'entrée de son `UpdateRobo` (ligne `R`), on remplit sa boîte aux lettres comme le jeu l'a
//! trouvée (ligne `M`), puis on rejoue ses pas avec [`Mover::step_fighting`] tant que dure la
//! réaction : sursaut (palier 2), DOWN (palier 3), relevé (palier 4). Chaque pas est comparé à
//! la ligne `R` suivante : position, élan, drapeau, état, décomptes, usure, PV,
//! invulnérabilité, coup de face, airdashes, DOWN subis, normale du mur, arrêt au mur. Un coup
//! reçu pendant la réaction (ligne `M`) est remis dans la boîte au bon pas.
//!
//! Une fois debout, l'IA reprend la main : on compare encore la reprise posée au premier pas
//! normal, puis la **santé seule** tant que dure l'invulnérabilité (palier 4) : décompte, et
//! chaque coup jeté comme le jeu le jette.
//!
//! Le pas du coup dépend aussi de ce que l'IA de l'adversaire voulait faire (marche, saut) :
//! on ne la connaît pas, la manette est laissée vide. Seule la vitesse au sol en dépend (le
//! recul remplace l'élan), elle n'est comparée qu'à partir du premier pas de sursaut. Quand
//! le Robo guetté est le nôtre et que le relevé note la manette (lignes `K`, `mash_real`),
//! chaque pas reçoit la lecture faite juste avant lui : martelage, appuis ignorés pendant
//! une réaction, airdash au premier pas normal.
//!
//! Sans ROM ou sans relevé, le test l'annonce et se termine.

use std::collections::BTreeMap;

use hadron_assets::{
    CLEAN, load_bubble, load_collision_world, load_push_radius, load_react_params, load_tuning,
};
use hadron_fx::{Angle, Fx32, Vec3};
use hadron_sim::Buttons;
use hadron_sim::Pad;
use hadron_sim::animation::{Animator, Context};
use hadron_sim::bout::{self, Bout, Phase, Verdict};
use hadron_sim::hit::Mailbox;
use hadron_sim::push::{Body as PushBody, push_apart};
use hadron_sim::react::{self, Down, Health, Outcome, Reaction, Rules, Timer};
use hadron_sim::tuning::RoboTuning;
use hadron_sim::vertical::Vertical;
use hadron_sim::walk::{Airdash, Hits, Mover, MoverParams, Terrain, Walker};

use crate::files::{repo_root, rom};

/// D'où viennent les coups rejoués : un relevé, le Robo guetté, ses fiches, l'arène.
struct Source {
    /// Le relevé, dans `traces/`.
    log: &'static str,
    /// Le Robo guetté (`qui` des lignes `R`, `M`, `P`, `T`, `F`) ; l'autre est sa cible.
    who: &'static str,
    other: &'static str,
    body: &'static str,
    leg: &'static str,
    arena: &'static str,
    /// Vrai combat : KO permis, et la phase du combat (lignes `G`) dit si les coups comptent.
    real: bool,
    /// La poussée entre Robos (`PushRobos`, EXP-021), jouée à la fin de chaque tour : le relevé
    /// de `push_real.lua` (centres des deux Robos et position de l'adversaire, à l'entrée de
    /// `PushRobos`) et la fiche du corps de l'adversaire (son rayon). `None` : pas de poussée.
    pushes: Option<(&'static str, &'static str)>,
}

/// L'adversaire de l'arène de test, touché par notre Basic Gun (EXP-022, relevé 1).
const GARAGE: Source = Source {
    log: "react_probe.log",
    who: "2",
    other: "1",
    body: "perform/body/SP_05.bin",
    // Il porte des jambes factices (`LLG_DUMMY`, aucune fiche chargée), mais son bloc de
    // réglages est celui de `SP_05` avec les Standard Legs (`leg001`).
    leg: "perform/leg/leg001.bin",
    arena: "stage/stage018_HIT.lz/stg.nsbmd",
    real: false,
    pushes: None,
};

/// Notre Robo (`SP_07`, Standard Legs) touché par l'IA d'un vrai combat, jusqu'au KO (EXP-024,
/// point 2, `tools/bizhawk-lua/hurt_real.lua`) ; arène `stage001` (fichiers chargés, lignes `L`).
const REAL: Source = Source {
    log: "hurt_real.log",
    who: "1",
    other: "2",
    body: "perform/body/SP_07.bin",
    leg: "perform/leg/leg001.bin",
    arena: "stage/stage001_HIT.lz/stg.nsbmd",
    real: true,
    pushes: None,
};

/// Le même vrai combat, mais notre Robo martèle quand il est couché, appuie pendant ses
/// sursauts et relevés, et saute debout (complément avant la Phase 8,
/// `tools/bizhawk-lua/mash_real.lua`) : la manette lue par le jeu (lignes `K`) est rejouée.
const MASH: Source = Source {
    log: "mash_real.log",
    // Sursaut en l'air après un coup reçu en airdash, à 20,8 de haut : 4 tours où le jeu
    // écarte notre Robo de 0,02 à 0,14 en x et z, élan intact. Ce n'est pas le décor : c'est
    // `PushRobos`, qui compare deux cercles **à plat** (la hauteur n'y compte pas) ; vus de
    // dessus, l'adversaire au sol est à 7,6 de nous, moins que 4,0 + 4,5 (EXP-036, relevé 21).
    pushes: Some(("push_real.log", "perform/body/TF_01.bin")),
    ..REAL
};
/// Le même vrai combat avec 4 000 PV au départ (rattrapage avant la sous-étape 7, EXP-036
/// relevé 22, `mash_more_push.lua`) : plus de DOWN, donc les quatre motifs de martelage
/// (« A, B », « A, rien », « A tenu », « A, A, B, B » : `S + 0x58` mod 4) et des DOWN loin d'un
/// mur ; poussée entre Robos jouée (`push_more.log`).
const MASH_MORE: Source = Source {
    log: "mash_more.log",
    pushes: Some(("push_more.log", "perform/body/TF_01.bin")),
    ..REAL
};
/// Le sol de l'arène de test (0,1).
const FLOOR: Fx32 = Fx32::from_raw(410);

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

fn vec3(f: &[&str]) -> Vec3 {
    Vec3::from_raw([n(f[0]), n(f[1]), n(f[2])])
}

/// L'adversaire à l'entrée de son `UpdateRobo` (ligne `R`, champs après « R;image;qui »).
#[derive(Clone, Debug)]
struct Seen {
    flag: u8,
    airdashes: i8,
    state: i8,
    from_front: bool,
    stopped: bool,
    guard: i8,
    total: i16,
    left: i16,
    lag_bonus: i16,
    wear: i16,
    hp: i32,
    downs: i32,
    speed: i32,
    position: Vec3,
    velocity: Vec3,
    direction: Vec3,
    landed: i32,
    ground: Vec3,
    wall: Vec3,
    height: i32,
    sees: bool,
    turn: i8,
    anim: i32,
    clock: i32,
    rotation: [i32; 9],
    look: Vec3,
    playing: i32,
    /// `u16 S + 0x16` : les boutons du dernier martelage (absent des plus vieux relevés : 0).
    mash: u16,
    /// `u16 S + 0x18` : pas d'élan restants d'un airdash.
    dash_left: u16,
    /// `S + 0x60` : la secousse du martelage.
    shake: i32,
}

fn seen(f: &[&str]) -> Seen {
    // `f[0]` = première colonne après « R;image;qui » : les 12 octets de S + 0 à S + 0xB.
    let byte = |k: usize| n(f[k]);
    Seen {
        flag: byte(1) as u8,
        airdashes: byte(3) as u8 as i8,
        state: byte(4) as u8 as i8,
        from_front: byte(7) != 0,
        stopped: byte(8) != 0,
        guard: byte(9) as u8 as i8,
        total: n(f[13]) as i16,
        left: n(f[14]) as i16,
        lag_bonus: n(f[15]) as i16,
        wear: n(f[16]) as i16,
        hp: n(f[18]),
        downs: n(f[20]),
        speed: n(f[23]),
        position: vec3(&f[24..27]),
        velocity: vec3(&f[27..30]),
        direction: vec3(&f[30..33]),
        wall: vec3(&f[33..36]),
        landed: n(f[46]),
        ground: vec3(&f[47..50]),
        height: n(f[57]),
        sees: byte(0) != 0,
        turn: byte(10) as u8 as i8,
        anim: n(f[19]),
        clock: n(f[21]),
        rotation: std::array::from_fn(|i| n(f[36 + i])),
        look: vec3(&f[58..61]),
        playing: n(f[61]),
        mash: f.get(62).map_or(0, |s| n(s) as u16),
        dash_left: n(f[12]) as u16,
        shake: n(f[22]),
    }
}

/// La boîte aux lettres telle que le jeu l'ouvre (ligne `M`, 12 mots), et le regard du Robo.
struct Opened {
    thrown: bool,
    mailbox: Mailbox,
    look: Vec3,
}

fn opened(f: &[&str]) -> Opened {
    // `f[0]` = [sp + 0x30], `f[1]` = mode, `f[2..14]` = la boîte, `f[14..17]` = le regard.
    let w: Vec<i32> = f[2..14].iter().map(|s| n(s)).collect();
    let lo = |v: i32| (v & 0xFFFF) as u16;
    let hi = |v: i32| ((v >> 16) & 0xFFFF) as u16;
    Opened {
        thrown: n(f[0]) != 0,
        mailbox: Mailbox {
            open: (w[0] & 0xFF) as u8,
            kind: hi(w[0]) as i16,
            direction: Vec3::from_raw([w[1], w[2], w[3]]),
            count: w[4],
            class: (w[5] & 0xFF) as u8,
            damage: lo(w[6]) as i16,
            hit_1a: hi(w[6]) as i16,
            hit_1c: w[7],
            hit_20: lo(w[8]),
            hitstun: hi(w[8]),
            hit_24: lo(w[9]),
            hit_28: w[10],
            hit_2c: lo(w[11]),
            hit_2e: hi(w[11]),
        },
        look: vec3(&f[14..17]),
    }
}

/// Le bloc de réglages relevé (ligne `T`, 13 mots de `S + 0x39F8`), champ par champ.
fn tuning(w: &[i32]) -> RoboTuning {
    let lo = |v: i32| (v & 0xFFFF) as u16;
    let hi = |v: i32| ((v >> 16) & 0xFFFF) as u16;
    let fx = Fx32::from_raw;
    RoboTuning {
        ground_max_speed: fx(w[0]),
        ground_accel: fx(w[2]),
        max_turn: lo(w[3]) as i16,
        value_3a06: hi(w[3]) as i16,
        jump_height: fx(w[4]),
        jump_pushes: lo(w[5]) as i16,
        air_max_speed: hi(w[5]),
        air_accel: fx(w[6]),
        max_landing_lag: lo(w[7]) as i16,
        gravity_factor: hi(w[7]),
        airdash_prep: lo(w[8]) as i16,
        airdash_lag_bonus: hi(w[8]) as i16,
        value_3a1c: fx(w[9]),
        airdash_steps: lo(w[10]),
        airdash_speed: fx(w[11]),
        airdash_count: lo(w[12]) as i16,
        extra_count: hi(w[12]) as i16,
    }
}

/// Le Robo de notre simulation, remis dans l'état relevé.
fn mover_from(s: &Seen) -> (Mover, Health) {
    let timer = Timer {
        left: s.left,
        total: s.total,
    };
    let reaction = match s.state {
        0 | 6 => None,
        9 => Some(Reaction::Flinch(timer)),
        10 => Some(Reaction::Down(Down {
            timer,
            stopped: s.stopped,
            long: false,
        })),
        other => panic!("état {other} : pas un départ d'épisode"),
    };
    // Un airdash en cours (`S + 4` = 6) : `S + 0x24` compte sa préparation, `S + 0x18` son élan.
    let airdash = (s.state == 6).then_some(Airdash {
        kind: hadron_sim::walk::AirdashKind::Dash,
        prep_left: s.left,
        dash_left: s.dash_left,
    });
    let (lag, total) = if reaction.is_some() || airdash.is_some() {
        (0, 0)
    } else {
        (s.left, s.total)
    };
    let mover = Mover {
        walker: Walker {
            position: s.position,
            velocity: s.velocity,
            direction: s.direction,
            speed: Fx32::from_raw(s.speed),
            flag: s.flag,
            ground: s.ground,
        },
        vertical: Vertical {
            y: s.position.y,
            vy: s.velocity.y,
            airborne: s.flag == 2,
            // Inconnu du relevé : sans effet pendant la réaction (A n'est pas écouté).
            pushes_left: 0,
            landed: (s.landed != 0).then_some(Fx32::from_raw(s.landed)),
            landing_lag: lag,
            landing_total: total,
            recovering: lag > 0,
            lag_bonus: s.lag_bonus,
        },
        airdashes: s.airdashes,
        airdash,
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
        wall: s.wall,
        blind_look: None,
        surface: hadron_sim::walk::Surface::default(),
    };
    let health = Health {
        hp: s.hp,
        wear: s.wear,
        guard: s.guard,
        from_front: s.from_front,
        downs: s.downs,
        // `S + 0x16` : seul le martelage s'en sert.
        mash: Buttons::from_bits(s.mash),
        shake: s.shake,
        combo: Default::default(),
    };
    (mover, health)
}

/// Compare notre Robo au relevé ; `speed` : comparer aussi la vitesse au sol.
fn check(frame: u32, mover: &Mover, health: &Health, s: &Seen, speed: bool) {
    let state = mover.reaction.map_or(0, Reaction::state);
    let total = mover
        .reaction
        .map_or(mover.vertical.landing_total, |r| r.timer().total);
    let w = &mover.walker;
    let ours = (
        w.position.raw(),
        w.velocity.raw(),
        w.flag,
        state,
        mover.countdown(),
        total,
        (health.wear, health.hp, health.guard, health.from_front),
        (mover.airdashes, health.downs, mover.wall.raw()),
    );
    let game = (
        s.position.raw(),
        s.velocity.raw(),
        s.flag,
        s.state,
        s.left,
        s.total,
        (s.wear, s.hp, s.guard, s.from_front),
        (s.airdashes, s.downs, s.wall.raw()),
    );
    assert_eq!(
        ours, game,
        "pas {frame} : (position, élan, drapeau, état, S+0x24, S+0x22, (usure, PV, invulnérabilité, de face), (airdashes, DOWN subis, mur))"
    );
    if speed {
        assert_eq!(w.speed.raw(), s.speed, "pas {frame} : vitesse au sol");
    }
    assert_eq!(
        (health.mash.bits(), health.shake),
        (s.mash, s.shake),
        "pas {frame} : (boutons du dernier martelage S + 0x16, secousse S + 0x60)"
    );
    // `S + 8` n'a de sens que pendant le DOWN (il garde ensuite sa dernière valeur).
    if let Some(Reaction::Down(down)) = mover.reaction {
        assert_eq!(
            down.stopped, s.stopped,
            "pas {frame} : arrêt au mur (S + 8)"
        );
    }
}

/// Le chef d'orchestre de l'adversaire, remis dans l'état relevé.
fn animator_from(s: &Seen) -> Animator {
    Animator {
        state: s.anim,
        clock: s.clock,
        playing: s.playing,
        look: s.look,
        turn: s.turn,
        rotation: s.rotation,
        restarted: false,
        footstep: false,
    }
}

/// L'animation comparée au relevé : état, horloge, case jouée, regard, orientation.
fn check_animation(frame: u32, a: &Animator, s: &Seen) {
    assert_eq!(
        (a.state, a.clock, a.playing, a.look.raw(), a.rotation),
        (s.anim, s.clock, s.playing, s.look.raw(), s.rotation),
        "pas {frame} : (état d'animation, horloge, case jouée, regard, orientation)"
    );
}

/// La santé seule comparée au relevé : PV, usure, invulnérabilité.
fn check_health(frame: u32, health: &Health, s: &Seen) {
    assert_eq!(
        (health.hp, health.wear, health.guard),
        (s.hp, s.wear, s.guard),
        "pas {frame} : (PV, usure, invulnérabilité)"
    );
}

/// Ce que le relevé a fait jouer.
#[derive(Debug, Default)]
struct Replayed {
    /// Les pas des coups qui commencent un épisode.
    episodes: Vec<u32>,
    /// Pas rejoués et comparés.
    steps: usize,
    /// Coups lus pendant un sursaut (relances).
    rehits: usize,
    /// Les pas où un DOWN commence.
    downs: Vec<u32>,
    /// Coups reçus à terre (relances).
    relaunches: usize,
    /// Pas rejoués à terre.
    lying_steps: usize,
    /// Arrêts nets contre un mur pendant un DOWN.
    walls: usize,
    /// Les pas où le relevé commence.
    get_ups: Vec<u32>,
    /// Pas d'invulnérabilité suivis debout (santé seule).
    guarded_steps: usize,
    /// Coups jetés (invulnérable).
    thrown: usize,
    /// Pas de réaction dont l'animation est comparée.
    animated: usize,
    /// Départs ou relances de DOWN dont le regard est comparé.
    faced: usize,
    /// Boîtes dont l'octet « ouverte » est comparé.
    opens: usize,
    /// Reprises posées au premier pas normal après un sursaut : (pas, S + 0x24).
    lags: Vec<(u32, i16)>,
    /// Pas couchés où le martelage a raccourci le DOWN.
    mashed: usize,
    /// Épisodes commencés par un coup reçu en l'air.
    air_hits: usize,
    /// Dont pendant un airdash (`S + 4` = 6).
    airdash_hits: usize,
    /// Tours où la poussée entre Robos a déplacé le Robo guetté (`Source::pushes`).
    pushed: usize,
}

/// Rejoue les réactions du Robo guetté par `source` ; `None` sans ROM ou sans relevé.
fn replay(source: &Source) -> Option<Replayed> {
    let root = repo_root();
    let rom = rom()?;
    let path = root.join("traces").join(source.log);
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : relevé ignoré.", path.display());
        return None;
    };
    let (who, other) = (Some(source.who), Some(source.other));
    // La phase du combat à chacun de nos pas (lignes `G`, vrai combat seulement).
    let mut phases = BTreeMap::new();

    let mut steps: Vec<(u32, Seen)> = Vec::new();
    let mut boxes = BTreeMap::new();
    // Les replacements du Robo guetté par le script (dès qu'il revient à l'état normal) :
    // image → position. Au garage, seuls x et z sont réécrits (y = celui du Robo) ; en vrai
    // combat (`hurt_real`, `mash_real`), y aussi : la hauteur de l'adversaire.
    let mut placed = BTreeMap::new();
    // Notre position à chaque pas (la cible de l'adversaire).
    let mut ours = BTreeMap::new();
    let mut block = None;
    let mut sheet = None;
    // La manette : chaque lecture du jeu (ligne `K`, en fin de tour) sert au pas suivant
    // (EXP-016). `pads` : image de notre pas → la dernière lecture faite avant lui. Sans
    // lignes `K` (relevés à manette vide), la manette reste vide.
    let mut pad = Pad::default();
    let mut pads = BTreeMap::new();
    // La poussée entre Robos (relevé 21) : image du tour → (notre centre, position et centre de
    // l'adversaire), lignes `IN` de `push_real.lua` ; et les rayons des deux corps.
    let mut pushes: BTreeMap<u32, (Vec3, Vec3, Vec3)> = BTreeMap::new();
    let mut radii = (Fx32::ZERO, Fx32::ZERO);
    // Le sous-état de l'autre Robo (`S + 4`, 5ᵉ octet des lignes `R`) : en attaque chargée (8),
    // il n'est pas repoussé, mais il pousse le nôtre (EXP-021, EXP-031 ; relevé 22).
    let mut other_states: BTreeMap<u32, i8> = BTreeMap::new();
    for line in text.lines().filter(|l| l.starts_with("R;")) {
        let f: Vec<&str> = line.split(';').collect();
        if f[2] == source.other {
            other_states.insert(f[1].parse().expect("image"), n(f[7]) as i8);
        }
    }
    if let Some((log, other_body)) = source.pushes {
        let text =
            std::fs::read_to_string(root.join("traces").join(log)).expect("relevé de la poussée");
        for line in text.lines().filter(|l| l.starts_with("IN;")) {
            let f: Vec<&str> = line.split(';').collect();
            let image: u32 = f[1].parse().expect("image");
            pushes.insert(image, (vec3(&f[7..10]), vec3(&f[10..13]), vec3(&f[13..16])));
        }
        radii = (
            load_push_radius(rom, source.body).expect("rayon"),
            load_push_radius(rom, other_body).expect("rayon de l'adversaire"),
        );
    }
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let at = f.get(2).copied();
        match f[0] {
            "K" => pad = pad.read(Buttons::from_bits(n(f[2]) as u16)),
            "R" if at == who => {
                pads.insert(n(f[1]) as u32, pad);
                steps.push((n(f[1]) as u32, seen(&f[3..])));
            }
            "R" if at == other => {
                ours.insert(n(f[1]) as u32, vec3(&f[27..30]));
            }
            "M" if at == who => {
                boxes.insert(n(f[1]) as u32, opened(&f[3..]));
            }
            "P" if at == who => {
                placed.insert(n(f[1]) as u32, vec3(&f[3..6]));
            }
            "G" => {
                phases.insert(n(f[1]) as u32, n(f[2]));
            }
            "T" if f.get(1).copied() == who => {
                block = Some(f[2..].iter().map(|s| n(s)).collect::<Vec<_>>())
            }
            "F" if f.get(1).copied() == who => {
                sheet = Some(f[3..].iter().map(|s| n(s)).collect::<Vec<_>>())
            }
            _ => {}
        }
    }

    // Les réglages du Robo : sa fiche dans la ROM, comparée à celle que le jeu lit.
    let params = load_react_params(rom, source.body, CLEAN).expect("fiche du corps");
    let sheet = sheet.expect("ligne F");
    assert_eq!(params.endurance, sheet[0] as i16, "body + 0x184");
    assert_eq!(params.recoil, sheet[1] as i16, "body + 0x188");
    assert_eq!(params.stun_time, (sheet[1] >> 16) as i16, "body + 0x18A");
    assert!(!params.steady, "body + 0x1FA = {}", sheet[29] >> 16);
    // Ses réglages de déplacement : ceux des fiches du corps et des jambes.
    let (standard, common) = load_tuning(rom, source.body, source.leg).expect("fiches");
    let observed = tuning(&block.expect("ligne T"));
    assert_eq!(observed, standard, "bloc de réglages du Robo guetté");
    let moves: MoverParams =
        observed.mover_params(&common, FLOOR, hadron_sim::tuning::BodyTraits::default());
    let height = Fx32::from_raw(steps[0].1.height);
    let terrain = Terrain {
        world: load_collision_world(rom, source.arena).expect("monde"),
        bubble: load_bubble(rom, source.body, height).expect("bulle"),
    };
    // Ce que l'arbitre impose au pas qui commence à l'image `frame` : au garage, toujours la
    // même chose ; en vrai combat, la phase lue à l'entrée de notre `UpdateRobo` du même pas
    // (6 ou 7 : les coups ne comptent plus).
    let rules = |frame: u32| -> Rules {
        if !source.real {
            return Rules::GARAGE;
        }
        let phase = phases.range(..=frame).next_back().map_or(5, |(_, &p)| p);
        Rules {
            no_ko: false,
            spared: phase == 6 || phase == 7,
        }
    };

    let mut replayed = Replayed::default();
    let mut k = 0;
    while k + 1 < steps.len() {
        let (frame, ref before) = steps[k];
        // Un épisode commence par un coup lu debout, depuis l'état normal.
        let starts = matches!(before.state, 0 | 6) && boxes.get(&frame).is_some_and(|o| !o.thrown);
        if !starts {
            k += 1;
            continue;
        }
        replayed.episodes.push(frame);
        if before.flag == 2 {
            replayed.air_hits += 1;
        }
        if before.state == 6 {
            replayed.airdash_hits += 1;
        }
        let (mut mover, mut health) = mover_from(before);
        let mut animator = animator_from(before);
        let mut mailbox = Mailbox::default();
        let mut first = true;
        loop {
            // Le relevé peut s'arrêter au milieu d'une réaction (le DOWN de 255 pas du KO).
            if k + 1 >= steps.len() {
                break;
            }
            let (frame, _) = steps[k];
            let (next_frame, ref next) = steps[k + 1];
            let mut look = Vec3::ZERO;
            if let Some(o) = boxes.get(&frame) {
                mailbox = o.mailbox;
                look = o.look;
                if o.thrown {
                    replayed.thrown += 1;
                } else if matches!(mover.reaction, Some(Reaction::Down(_))) {
                    replayed.relaunches += 1;
                } else if !first {
                    replayed.rehits += 1;
                }
            }
            let was_reacting = mover.reaction.is_some();
            let was_down = match mover.reaction {
                Some(Reaction::Down(d)) => Some(d),
                _ => None,
            };
            let before_step = mover;
            let from_front = health.from_front;
            let shake = health.shake;
            let fought = mover.step_fighting(
                pads.get(&frame).copied().unwrap_or_default(),
                Angle::ZERO,
                Vec3::ZERO,
                &moves,
                &terrain,
                None,
                None,
                None,
                Hits {
                    mailbox: &mut mailbox,
                    health: &mut health,
                    params: &params,
                    look,
                    moving_look: None,
                    sees: steps[k].1.sees,
                    rules: rules(frame),
                    auto_shield: false,
                },
                None,
            );
            replayed.steps += 1;
            k += 1;
            // Le tour d'affichage qui suit ramène des PV négatifs (coup fatal) à 0 (EXP-023).
            bout::clamp_shown(&mut health.hp);
            // Un replacement entre les deux pas : on le fait aussi.
            if let Some((_, &at)) = placed.range(frame + 1..=next_frame).next_back() {
                mover.walker.position = at;
                mover.vertical.y = at.y;
            }
            // La poussée entre Robos, à la fin du tour (`PushRobos`) : notre position simulée,
            // les centres et la position de l'adversaire notés à son entrée (relevé 21).
            if let Some(&(our_center, their_position, their_center)) = pushes.get(&frame) {
                let mut ours = PushBody {
                    position: mover.walker.position,
                    center: our_center,
                    radius: radii.0,
                    holds_other: mover.charging.is_some(),
                };
                // Son sous-état après son pas : celui de sa ligne `R` suivante.
                let charging = other_states
                    .range(frame + 1..)
                    .next()
                    .is_some_and(|(_, &state)| state == 8);
                let mut theirs = PushBody {
                    position: their_position,
                    center: their_center,
                    radius: radii.1,
                    holds_other: charging,
                };
                push_apart(&mut ours, &mut theirs);
                if ours.position != mover.walker.position {
                    mover.walker.position = ours.position;
                    mover.vertical.y = ours.position.y;
                    replayed.pushed += 1;
                }
            }
            check(next_frame, &mover, &health, next, was_reacting);
            // Le chef d'orchestre, à la fin du pas (notre Robo à la position du relevé).
            let ctx = Context {
                bomb: None,
                pod_launch: None,
                lava_span: params.long_down_time,
                sees: steps[k - 1].1.sees,
                target: ours.get(&frame).copied().unwrap_or(Vec3::ZERO),
                max_speed: moves.walk.max_speed,
                airdash_prep: moves.airdash.prep_steps,
                gun: None,
                from_front,
                shake,
                facing: fought.facing,
                eye: hadron_sim::animation::EYE_OFFSET,
                other_shooting: false,
            };
            animator.step(&before_step, &mover, &ctx);
            if was_reacting {
                check_animation(next_frame, &animator, next);
                replayed.animated += 1;
            } else {
                // Le pas du coup : l'animation vient de ce que l'IA faisait (inconnu) ; seul le
                // regard imposé par un DOWN est comparé, puis on repart du relevé.
                if fought.facing.is_some() {
                    assert_eq!(
                        (animator.look.raw(), animator.rotation),
                        (next.look.raw(), next.rotation),
                        "pas {next_frame} : regard face au coup"
                    );
                    replayed.faced += 1;
                }
                animator = animator_from(next);
            }
            // La boîte telle que le pas la laisse : « ouverte » ou non au prochain coup.
            if let Some(o) = boxes.get(&next_frame) {
                assert_eq!(
                    mailbox.open, o.mailbox.open,
                    "pas {next_frame} : boîte ouverte"
                );
                replayed.opens += 1;
            }
            first = false;
            match (was_down, mover.reaction) {
                (None, Some(Reaction::Down(_))) => replayed.downs.push(next_frame),
                (Some(before), Some(Reaction::Down(after))) => {
                    replayed.lying_steps += 1;
                    // Un pas couché normal retire 1 ; un martelage, 2 de plus.
                    if before.timer.left - after.timer.left == 3 {
                        replayed.mashed += 1;
                    }
                    if after.stopped && !before.stopped {
                        replayed.walls += 1;
                    }
                }
                _ => {}
            }
            if let (Some(_), Some(Reaction::GetUp(_))) = (was_down, mover.reaction) {
                replayed.get_ups.push(next_frame);
            }
            if mover.reaction.is_none() {
                // Le premier pas normal après la réaction : seule la reprise posée et la santé
                // sont comparées (l'IA reprend la main, et l'adversaire est replacé).
                if k + 1 < steps.len() {
                    let (frame, _) = steps[k];
                    let look = match boxes.get(&frame) {
                        Some(o) => {
                            mailbox = o.mailbox;
                            replayed.thrown += usize::from(o.thrown);
                            o.look
                        }
                        None => Vec3::ZERO,
                    };
                    mover.step_fighting(
                        pads.get(&frame).copied().unwrap_or_default(),
                        Angle::ZERO,
                        Vec3::ZERO,
                        &moves,
                        &terrain,
                        None,
                        None,
                        None,
                        Hits {
                            mailbox: &mut mailbox,
                            health: &mut health,
                            params: &params,
                            look,
                            moving_look: None,
                            sees: steps[k].1.sees,
                            rules: rules(frame),
                            auto_shield: false,
                        },
                        None,
                    );
                    let (after_frame, ref after) = steps[k + 1];
                    // Une reprise posée, ou (A tout juste appuyé en l'air) un airdash :
                    // `S + 4` = 6, `S + 0x22` = ses pas de préparation.
                    let (state, total) = match mover.airdash {
                        Some(_) => (6, moves.airdash.prep_steps),
                        None => (0, mover.vertical.landing_total),
                    };
                    assert_eq!(
                        (state, mover.countdown(), total),
                        (after.state, after.left, after.total),
                        "pas {after_frame} : (état, S+0x24, S+0x22) après la réaction"
                    );
                    check_health(after_frame, &health, after);
                    replayed.lags.push((after_frame, after.total));
                    k += 1;
                }
                // L'invulnérabilité, debout : la santé seule, pas à pas, tant qu'elle dure
                // (position et élan dépendent de l'IA). Un coup lu met fin à l'épisode : il en
                // commence un autre.
                while health.guard > 0 && k + 1 < steps.len() {
                    let (frame, _) = steps[k];
                    let (next_frame, ref next) = steps[k + 1];
                    let opened = boxes.get(&frame);
                    if opened.is_some_and(|o| !o.thrown) {
                        break;
                    }
                    let invulnerable = health.tick();
                    if let Some(o) = opened {
                        mailbox = o.mailbox;
                        assert!(invulnerable, "pas {frame} : boîte jetée par le jeu");
                        let outcome = react::open(
                            &mut mailbox,
                            &mut health,
                            &params,
                            invulnerable,
                            o.look,
                            None,
                            rules(frame),
                        );
                        assert_eq!(outcome, Outcome::Nothing, "pas {frame}");
                        replayed.thrown += 1;
                    }
                    check_health(next_frame, &health, next);
                    replayed.guarded_steps += 1;
                    k += 1;
                }
                break;
            }
        }
    }
    eprintln!("{}, {replayed:?}", source.log);
    Some(replayed)
}

/// Les motifs de martelage jamais vus avant (EXP-036, relevé 22) : le même rejeu, plus long.
#[test]
fn every_mashing_pattern_matches_the_game() {
    let Some(replayed) = replay(&MASH_MORE) else {
        return;
    };
    eprintln!(
        "mash_more : {} coups, {} DOWN, {} pas couchés, {} martelés, {} arrêts au mur, {} poussés",
        replayed.episodes.len(),
        replayed.downs.len(),
        replayed.lying_steps,
        replayed.mashed,
        replayed.walls,
        replayed.pushed
    );
    assert_eq!(replayed.episodes.len(), 46, "quarante-six coups reçus");
    // Huit DOWN de suite : `S + 0x58` mod 4 passe deux fois par les quatre motifs (le relevé
    // finit par un verdict, ligne `W`, notre Robo encore debout).
    assert_eq!(replayed.downs.len(), 8, "huit DOWN : les quatre motifs");
    assert_eq!(
        replayed.mashed, 40,
        "pas couchés raccourcis par le martelage"
    );
    assert_eq!(
        replayed.walls, 4,
        "quatre arrêts au mur : les autres DOWN loin d'un mur"
    );
    assert_eq!(
        replayed.pushed, 26,
        "tours poussés par l'adversaire (attaque chargée comprise)"
    );
}

/// Notre Robo qui martèle couché, appuie pendant ses sursauts et relevés, et saute debout
/// (complément avant la Phase 8) : la manette du jeu rejouée pas à pas.
#[test]
fn our_mashing_in_a_real_combat_matches_the_game() {
    let Some(replayed) = replay(&MASH) else {
        return;
    };
    assert_eq!(replayed.episodes.len(), 14, "quatorze coups reçus");
    assert_eq!(replayed.air_hits, 7, "dont sept en l'air");
    assert_eq!(replayed.airdash_hits, 3, "dont trois pendant un airdash");
    assert_eq!(
        replayed.pushed, 4,
        "tours où PushRobos nous écarte de l'adversaire (en l'air, lui au sol)"
    );
    assert_eq!(replayed.rehits, 5, "coups reçus pendant un sursaut");
    assert_eq!(replayed.downs.len(), 2, "deux DOWN, dont celui du KO");
    assert_eq!(
        replayed.mashed, 8,
        "pas couchés raccourcis par le martelage"
    );
}

#[test]
fn reactions_match_the_game() {
    let Some(replayed) = replay(&GARAGE) else {
        return;
    };
    assert!(replayed.steps > 0, "aucun sursaut rejoué");
}

/// Notre Robo touché en vrai combat (EXP-024, point 2) : sursauts, DOWN, et le KO (DOWN de
/// 255 pas, interrompu par la fin du relevé).
#[test]
fn our_reactions_in_a_real_combat_match_the_game() {
    let Some(replayed) = replay(&REAL) else {
        return;
    };
    assert_eq!(replayed.episodes.len(), 8, "huit coups reçus");
    assert_eq!(replayed.downs.len(), 2, "deux DOWN, dont celui du KO");

    // La défaite : l'arbitre (`hadron_sim::bout`) depuis le pas du coup fatal (le dernier
    // noté en phase 5, ligne `G`) ; les PV comparés par le jeu (ligne `Y`), son verdict
    // (ligne `W`) et leurs images.
    let root = repo_root();
    let text = std::fs::read_to_string(root.join("traces").join(REAL.log)).expect("relevé");
    let (mut fatal, mut ko_seen, mut compared, mut verdict) = (None, false, None, None);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "G" if f[2] == "5" && !ko_seen => fatal = Some(n(f[1])),
            "G" if f[2] == "6" => ko_seen = true,
            "Y" => compared = Some([n(f[2]), n(f[3])]),
            "W" => verdict = Some((n(f[1]), n(f[2]))),
            _ => {}
        }
    }
    let (fatal, hp) = (fatal.expect("phase 5"), compared.expect("ligne Y"));
    let (verdict_frame, code) = verdict.expect("ligne W");
    // Le guetteur, après le pas du coup fatal : nos PV à 0, l'adversaire intact.
    let mut bout = Bout::new(false, 0);
    let (mut ours, mut theirs) = (hp[0], hp[1]);
    bout.watch([&mut ours, &mut theirs], 1000);
    // Puis un tour de KO toutes les 2 images (un pas, ou l'affichage seul).
    let mut turns = 0;
    while !matches!(bout.phase, Phase::Over(_)) {
        bout.after_ko([ours, theirs]);
        turns += 1;
    }
    assert_eq!(bout.phase, Phase::Over(Verdict::Loss));
    assert_eq!(Verdict::Loss.code(), code, "verdict du jeu ([r7 + 0xC4])");
    eprintln!(
        "défaite : coup fatal à l'image {fatal}, verdict à {verdict_frame} ({} images), \
         {turns} tours de KO simulés",
        verdict_frame - fatal
    );
    // Le dernier tour commence 2 × (tours − 1) + 2 images après le coup fatal ; le micro du
    // verdict s'y déclenche une image plus tôt (comme la victoire de `ko_film` : 223 images).
    assert_eq!(
        2 * turns - 1,
        verdict_frame - fatal,
        "verdict au tour du jeu"
    );
}
