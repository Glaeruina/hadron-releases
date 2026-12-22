//! La passation du dé au combat contre le jeu (EXP-034, palier 4, pas 4d) : relevé 6
//! (`tools/bizhawk-lua/cube_robo.lua`), notre Robo dans ses ~45 premiers pas après la sortie.
//!
//! Le Robo est repris au tour où il vient de sortir (`S + 2` = 3, avant son premier
//! `UpdateRobo`) : on le convertit en Robo de combat ([`Rider::mover`], [`Rider::animator`]),
//! puis notre `Training` (arène `stage001`, réglages de `SP_07`) le fait avancer avec les
//! lectures de manette relevées (lignes `K`, notées après chaque pas : elles servent au pas
//! suivant) ; l'adversaire est posé à sa place relevée. À chaque tour : position, élan,
//! drapeau du sol, état, horloge et regard comparés au jeu.
//!
//! Même contrôle sur la marche du relevé 7 d'EXP-036 : sur la glace de `stage013` (palier 2)
//! et, en témoin, dans `stage016`.
//!
//! Sans ROM, le test l'annonce et s'arrête ; un film absent est sauté.

use hadron_sim::sound::{Music, RoboSound, SoundRequest, StageSound};
use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::{OUR_BODY, load_our_params, load_poser, load_terrain};
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};
use hadron_sim::Buttons;
use hadron_sim::bout::{Bout, Phase, Verdict};
use hadron_sim::camera::{Camera, CameraView};
use hadron_sim::rider::Rider;
use hadron_sim::training::ArenaGate;

use crate::files::{repo_root, rom, trace};

fn offsets() -> Vec<usize> {
    (0x000..0x140)
        .step_by(4)
        .chain((0x2F0..0x380).step_by(4))
        .chain((0x3A90..0x3AD0).step_by(4))
        .collect()
}

/// Une caméra du jeu, depuis les 38 mots (décimaux) de sa fiche (ligne `E`).
fn camera_from(words: &[&str]) -> Camera {
    let w: Vec<i32> = words
        .iter()
        .take(38)
        .map(|v| v.parse::<i64>().expect("mot") as i32)
        .collect();
    let vec3 = |at: usize| Vec3::from_raw([w[at / 4], w[at / 4 + 1], w[at / 4 + 2]]);
    let half = |at: usize| {
        let word = w[at / 4] as u32;
        if at.is_multiple_of(4) {
            word as u16
        } else {
            (word >> 16) as u16
        }
    };
    Camera {
        eye: vec3(0x14),
        target: vec3(0x20),
        pitch: Angle::from_raw(half(0x78)),
        angle: Angle::from_raw(half(0x72)),
        yaw: Angle::from_raw(half(0x76)),
        yaw_speed: half(0x88) as i16,
        distance: Fx32::from_raw(w[0x6C / 4]),
        view: CameraView::Overhead,
        fade: Fx32::from_raw(w[0x90 / 4]),
        clock: Fx32::from_raw(w[0x8C / 4]),
    }
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).expect("hexadécimal")
}

/// Un nombre décimal signé d'une ligne de film.
fn n(s: &str) -> i32 {
    s.parse::<i64>().expect("nombre") as i32
}

/// La boîte aux lettres à partir de ses 12 mots (`S + 0x374`, ordre de
/// [`hadron_sim::hit::Mailbox`]), en décimal signé.
fn mailbox_from(words: &[&str]) -> hadron_sim::hit::Mailbox {
    let w: Vec<u32> = words.iter().map(|v| n(v) as u32).collect();
    let lo = |v: u32| v as u16;
    let hi = |v: u32| (v >> 16) as u16;
    hadron_sim::hit::Mailbox {
        open: w[0] as u8,
        kind: hi(w[0]) as i16,
        direction: Vec3::from_raw([w[1] as i32, w[2] as i32, w[3] as i32]),
        count: w[4] as i32,
        class: w[5] as u8,
        damage: lo(w[6]) as i16,
        hit_1a: hi(w[6]) as i16,
        hit_1c: w[7] as i32,
        hit_20: lo(w[8]),
        hitstun: hi(w[8]),
        hit_24: lo(w[9]),
        hit_28: w[10] as i32,
        hit_2c: lo(w[11]),
        hit_2e: hi(w[11]),
    }
}

/// Un Robo du jeu, en octets, adressé par son décalage d'origine.
struct Robo(std::collections::BTreeMap<usize, u8>);

impl Robo {
    fn parse(words: &[&str]) -> Self {
        let mut map = std::collections::BTreeMap::new();
        for (off, w) in offsets().into_iter().zip(words) {
            for (i, b) in hex(w).to_le_bytes().into_iter().enumerate() {
                map.insert(off + i, b);
            }
        }
        Self(map)
    }
    fn u8(&self, at: usize) -> u8 {
        self.0[&at]
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.u8(at), self.u8(at + 1)])
    }
    fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes([
            self.u8(at),
            self.u8(at + 1),
            self.u8(at + 2),
            self.u8(at + 3),
        ])
    }
    fn vec(&self, at: usize) -> Vec3 {
        Vec3::from_raw([self.i32(at), self.i32(at + 4), self.i32(at + 8)])
    }
    fn rider(&self) -> Rider {
        Rider {
            ground_flag: self.u8(1),
            aboard: self.u8(2) as i8,
            position: self.vec(0x70),
            previous: self.vec(0x88),
            direction: self.vec(0x94),
            look: self.vec(0xF4),
            rotation: Matrix33(std::array::from_fn(|i| self.i32(0x104 + 4 * i))),
            state: self.i32(0x48),
            dice_animation: self.i32(0x4C),
            animation_state: self.i32(0x54),
            clock: self.i32(0x5C),
            boost: self.i32(0x60),
            held_before: self.u16(0x16),
            marker: self.u16(0x28) as i16,
            skip: self.u16(0x376) as i16,
            center: self.vec(0x308),
            pelvis: self.vec(0x314),
        }
    }
}

/// Ce que l'on compare après chaque pas : position, élan, drapeau, état, horloge, regard, PV.
type Seen = (Vec3, Vec3, u8, i32, i32, Vec3, i32);

#[test]
fn the_robo_leaves_its_die_like_the_game() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    for (file, arena, until, touchable) in FILMS {
        let Ok(text) = std::fs::read_to_string(root.join("traces").join(file)) else {
            eprintln!("traces/{file} absent : sauté.");
            continue;
        };
        check_film(
            rom,
            &real_venue(rom, arena),
            &text,
            until,
            touchable,
            OUR_BODY,
            true,
        );
    }
}

/// L'arène de la fiche, et l'adversaire du vrai combat (`TF_01`) : les films sont pris dans
/// `vrai-combat-depart.State` (sa hauteur visée compte pour la ligne de vue).
fn real_venue(rom: &hadron_rom::Rom, arena: &str) -> Venue {
    let real = Venue::real();
    Venue {
        foe_body: real.foe_body,
        foe_parts: real.foe_parts,
        foe_legs: real.foe_legs,
        ..Venue::load(rom, arena).expect("affiche")
    }
}

/// Le corps « stable » (`SP_03`, `body + 0x1FA` = 1) posé dans la lave de `stage009` (EXP-036,
/// relevé 26, `lava_steady.lua` : le corps réécrit dans les cases du vrai combat) : ses deux
/// lectures du drapeau `dmg` sont sautées, il n'est jamais touché ; position, élan, drapeau et
/// PV identiques au jeu. L'animation n'est pas comparée : au pas qui suit la pose dans la fosse
/// (le Robo retombe de 0,34), le jeu joue l'atterrissage (état 17), nous l'état 11 `[INCONNU]`
/// (artefact de la pose par le script ; les animations de `SP_03` sont identiques au jeu,
/// EXP-025).
#[test]
fn a_steady_body_ignores_lava() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/launch_film_stage009_lave_sp03.log") else {
        return;
    };
    check_film(
        rom,
        &real_venue(rom, "stage009"),
        &text,
        None,
        true,
        "SP_03",
        false,
    );
}

/// L'écart connu d'un film : l'image où il commence et sa raison ; `None` : aucun.
type KnownGap = Option<(u32, &'static str)>;

/// Les films : le relevé 6 d'EXP-034 (`stage001`), la marche du relevé 7 d'EXP-036 sur la
/// glace de `stage013` et, en témoin, dans `stage016` (aucune surface spéciale), et le relevé
/// 10 : notre Robo posé sur le bloc de `stage014`, qui descend et remonte avec lui ; le
/// relevé 11 : notre Robo posé sur le tapis de `stage015`, qui l'emporte ; et le relevé 16 :
/// notre Robo posé dans une fosse de lave de `stage009`, **touchable** (dernier champ : il ouvre
/// sa boîte aux lettres, où il se dépose ses coups de lave) ; le relevé 18 : posé au-dessus d'un
/// pilier de feu de `stage027`, qui sort sous lui (IA adverse muette dans le jeu) ; le relevé
/// 23 : couché par un coup écrit dans sa boîte (ligne `X`), puis déplacé couché dans la lave de
/// `stage009` (ligne `L`) : le coup de lave reçu à terre (`body + 0x198`) ; le relevé 25 :
/// notre Robo marche contre le **flanc** d'un pilier de feu de `stage027` (bulle arrêtée par un
/// `msh_dmg` : coup de lave, puis contrôle en l'air pendant la projection).
///
/// Chaque film est comparé jusqu'à son écart connu, s'il en a un (image, raison) :
/// - `stage013` : aucun ; identique au jeu sur tout le film (départ sur la glace, 5 % de
///   l'écart rattrapé par pas, passage de la glace au rebord et retour, pente au pied d'un mur
///   à l'image 4305 : la gravité d'un pas entre dans l'élan avant `IntegrateMotion`, relevé
///   15 d'EXP-036) ;
/// - `stage016` : à l'image 4398, notre Robo reçoit un coup de l'IA adverse ; ce test pose
///   l'adversaire à sa place relevée mais ne joue pas ses attaques. (Un premier écart, à
///   l'image 4310, venait du test : l'adversaire du vrai combat est `TF_01`, pas `SP_05`, et
///   sa hauteur visée compte pour la ligne de vue.)
const FILMS: [(&str, &str, KnownGap, bool); 12] = [
    ("cube_robo.log", "stage001", None, false),
    ("launch_film_stage013_glace.log", "stage013", None, false),
    (
        "launch_film_stage016_glace.log",
        "stage016",
        Some((4398, "coup reçu de l'IA adverse, que ce test ne joue pas")),
        false,
    ),
    ("launch_film_stage014_bloc.log", "stage014", None, false),
    // EXP-057, pas 2d2 (`sound_film.lua`) : la même scène, avec les sons ; ceux de l'arène
    // (le bloc qui tremble et remonte) comparés à chaque tour.
    ("launch_film_stage014_son.log", "stage014", None, false),
    (
        "launch_film_stage015_tapis.log",
        "stage015",
        Some((4257, "coup reçu de l'IA adverse, que ce test ne joue pas")),
        false,
    ),
    ("launch_film_stage009_lave.log", "stage009", None, true),
    ("launch_film_stage027_pilier.log", "stage027", None, true),
    (
        "launch_film_stage009_lave_terre.log",
        "stage009",
        None,
        true,
    ),
    ("launch_film_stage027_flanc.log", "stage027", None, true),
    // EXP-054, relevé 1 (`acid_ko.lua`) : vrai KO dans l'acide de `stage043`, jusqu'au verdict.
    ("launch_film_stage043_acide.log", "stage043", None, true),
    // EXP-057, pas 2d5a (`sound_film.lua`, film `ko`) : le même KO, avec les sons (musique
    // coupée au KO, alerte coupée à chaque tour du KO).
    ("launch_film_stage043_acide_son.log", "stage043", None, true),
];

/// Notre Robo après sa sortie, tour par tour, contre le film `text` du lieu `venue`.
fn check_film(
    rom: &hadron_rom::Rom,
    venue: &Venue,
    text: &str,
    until: KnownGap,
    touchable: bool,
    body: &str,
    animation: bool,
) {
    let arena = &venue.name;
    let params = load_our_params(rom, venue, &Loadout::new(body)).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, venue, body).expect("arène"));
    let poser = Arc::new(load_poser(rom, body).expect("pose"));
    // Tout ce qui bouge dans l'arène : blocs, décor animé, tapis (EXP-036, palier 3).
    let motion =
        hadron_assets::load_arena_motion(rom, &venue.model, venue.belt_speed, &terrain.world)
            .expect("ce qui bouge");
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut scenes: Vec<&str> = Vec::new();
    for f in &lines {
        if f.len() > 1 && !scenes.contains(&f[1]) {
            scenes.push(f[1]);
        }
    }
    for scene in scenes {
        let lines: Vec<&Vec<&str>> = lines.iter().filter(|f| f[1] == scene).collect();
        // Le premier début de tour où notre Robo est sorti ; s'il a été posé ailleurs en
        // mémoire (relevé 10 d'EXP-036, ligne « placé »), le premier après.
        let placed = lines
            .iter()
            .position(|f| f[0] == "#" && f.get(3) == Some(&"placé"))
            .unwrap_or(0);
        let start = placed
            + lines[placed..]
                .iter()
                .position(|f| {
                    f[0] == "R" && f[3] == "T" && f[4] == "1" && Robo::parse(&f[5..]).u8(2) == 3
                })
                .expect("sortie");
        let exit = Robo::parse(&lines[start][5..]).rider();
        let mut training = params
            .training()
            .with_terrain(terrain.clone())
            .with_arena(motion.clone().with_decor_cues(venue.decor_cues))
            .with_poser(poser.clone());
        if touchable {
            training = training.with_hits(params.react);
        }
        training.mover = exit.mover();
        training.animator = exit.animator();
        // Un vrai combat : le KO est permis (EXP-054 : l'acide de `stage043`).
        training.bout = Bout::new(false, 0);
        // Ce que le Robo tire du sol à la fin de son pas d'avant (EXP-036) : la poussée du
        // sol (`S + 0xA0`) et la glace (`S + 0x3C` = 0) ; un Robo posé en mémoire sur un
        // tapis arrive avec la poussée du sol qu'il avait avant (relevé 11).
        let game = Robo::parse(&lines[start][5..]);
        training.mover.surface.push = game.vec(0xA0);
        training.mover.surface.ice = game.i32(0x3C) == 0;
        // La ligne de vue que le premier pas lit : celle de la nouvelle place, l'adversaire à
        // la sienne (`with_terrain` l'avait calculée depuis la place de départ du lieu).
        let foe_now = lines[start..]
            .iter()
            .find(|f| f[0] == "R" && f[3] == "T" && f[4] == "2")
            .map(|f| Robo::parse(&f[5..]).vec(0x70))
            .expect("adversaire");
        training.target = foe_now;
        // Un Robo posé ailleurs en mémoire : le jeu a calculé cette ligne de vue à la fin du
        // pas d'avant, depuis l'**ancienne** place (la dernière avant la ligne « placé »).
        let before_placed = |robo: &str| {
            (placed > 0)
                .then(|| {
                    lines[..placed]
                        .iter()
                        .rev()
                        .find(|f| f[0] == "R" && f[3] == "T" && f[4] == robo)
                        .map(|f| Robo::parse(&f[5..]).vec(0x70))
                })
                .flatten()
        };
        let placed_at = training.mover.walker.position;
        if let (Some(ours), Some(theirs)) = (before_placed("1"), before_placed("2")) {
            training.mover.walker.position = ours;
            training.target = theirs;
        }
        training.sees = training.look();
        training.mover.walker.position = placed_at;
        training.target = foe_now;
        // Les deux dernières lectures de la manette avant ce tour : la toute dernière sert au
        // premier pas, l'avant-dernière dit ce qui vient d'être appuyé.
        let reads: Vec<Buttons> = lines[..start]
            .iter()
            .filter(|f| f[0] == "K")
            .map(|f| Buttons::from_bits(hex(f[3]) as u16))
            .collect();
        for &held in &reads[reads.len() - 2..] {
            training.read_pad(held);
        }
        // La caméra du joueur 1 telle que le lancement l'a laissée (dernière sortie
        // d'`UpdateCamera` avant ce tour, lignes `E` des films de `launch_film.lua`) : la croix
        // se lit dans son angle. Les relevés sans caméra gardent celle de `Training`.
        let first_camera = lines.iter().find(|f| f[0] == "C").map(|f| f[4]);
        if let Some(cam) = first_camera
            && let Some(f) = lines[..start]
                .iter()
                .rev()
                .find(|f| f[0] == "E" && f[3] == cam)
        {
            training.camera = camera_from(&f[4..]);
        }
        // L'interrupteur des pièces mobiles : ouvert si le combat (phase 5) a déjà commencé,
        // sinon fermé jusqu'au premier tour de la phase 5 (il s'ouvre au tour suivant).
        let fighting = |f: &&Vec<&str>| f[0] == "T" && f.get(4) == Some(&"5");
        training.arena_gate = if lines[..start].iter().any(fighting) {
            ArenaGate::Open
        } else {
            ArenaGate::Closed
        };
        let mut compared = 0;
        let mut foe = Vec3::ZERO;
        // Les sons de l'arène du tour en cours dans le film (lignes `sA`, `sX` de StageSeStop),
        // comparés aux nôtres quand le tour suivant commence (EXP-057).
        let mut heard: Vec<SoundRequest> = Vec::new();
        let listened = file_has_sounds(&lines);
        let mut arena_sounds = 0;
        let ours_heard = |t: &hadron_sim::training::Training| -> Vec<SoundRequest> {
            t.sounds
                .iter()
                .copied()
                .filter(|r| {
                    // Le pupitre de notre Robo aussi (bilan de la Phase 9) : l'adversaire, posé
                    // par le film, ne fait pas ses propres gestes.
                    matches!(
                        r,
                        SoundRequest::Stage(_)
                            | SoundRequest::StageStop { .. }
                            | SoundRequest::Music(_)
                            | SoundRequest::Play { robo: 0, .. }
                            | SoundRequest::Stop { robo: 0, .. }
                    )
                })
                .collect()
        };
        // Le tour en cours (ligne `T` : compteur de boucle, phase du combat) et s'il a fait un
        // pas. Pendant le combat (phases 5 et 6), un tour entier de `Training::tick`, au
        // compteur du jeu : après le KO, un tour sur deux est un affichage seul, sans pas ni
        // ligne `R;P`, qui ramène les PV négatifs à 0 (EXP-023, EXP-054).
        let mut turn: Option<(u32, &str)> = None;
        let mut stepped = true;
        for f in &lines[start..] {
            if f[0] == "T" {
                // Le tour d'avant, s'il était un affichage seul du KO : joué maintenant.
                let shown_only = matches!(turn, Some((_, "6"))) && !stepped;
                if let Some((ticks, "6")) = turn
                    && !stepped
                {
                    training.bout.loop_ticks = ticks;
                    training.tick();
                }
                // Puis ses sons, qu'il ait fait un pas ou un affichage seul.
                if listened && turn.is_some() && (stepped || shown_only) {
                    assert_eq!(
                        ours_heard(&training),
                        heard,
                        "{arena}, {scene} image {} : sons du tour d'avant (arène, musique, notre pupitre)",
                        f[2]
                    );
                    arena_sounds += heard.len();
                }
                heard.clear();
                turn = f[3].parse().ok().zip(f.get(4).copied());
                stepped = false;
                // Le jeu encore au KO : notre arbitre aussi (pas de verdict trop tôt).
                if f.get(4) == Some(&"6") {
                    assert!(
                        matches!(training.bout.phase, Phase::Ko { .. }),
                        "{arena}, {scene} image {} : jeu au KO, nous {:?}",
                        f[2],
                        training.bout.phase
                    );
                }
            }
            // L'écart connu du film : on s'arrête avant.
            if let Some((image, reason)) = until
                && f[2].parse::<u32>().is_ok_and(|i| i >= image)
            {
                eprintln!("{arena}, {scene} : arrêt à l'image {image} ({reason})");
                break;
            }
            match (f[0], f.get(3).copied(), f.get(4).copied()) {
                ("T", _, Some("5")) if training.arena_gate == ArenaGate::Closed => {
                    training.arena_gate = ArenaGate::OpensNextTurn;
                }
                ("R", Some("T"), Some("2")) => foe = Robo::parse(&f[5..]).vec(0x70),
                ("R", Some("T"), Some("1")) => {
                    let game = Robo::parse(&f[5..]);
                    let ours: Seen = (
                        training.mover.walker.position,
                        training.mover.walker.velocity,
                        training.mover.walker.flag,
                        training.animator.state,
                        training.animator.clock,
                        training.animator.look,
                        training.health.hp,
                    );
                    let mut theirs: Seen = (
                        game.vec(0x70),
                        game.vec(0x7C),
                        game.u8(1),
                        game.i32(0x48),
                        game.i32(0x5C),
                        game.vec(0xF4),
                        game.i32(0x34),
                    );
                    if !animation {
                        // Film où seuls le mouvement et les PV sont comparés.
                        (theirs.3, theirs.4, theirs.5) = (ours.3, ours.4, ours.5);
                    }
                    assert_eq!(
                        ours, theirs,
                        "{arena}, {scene} image {} : notre Robo différent du jeu",
                        f[2]
                    );
                    compared += 1;
                }
                // La caméra du joueur 1 à la sortie de son pas de ce tour (elle passe avant les
                // Robos) : donnée par le film, comme la place de l'adversaire. Le Robo sort
                // avant l'autre : la caméra du jeu est encore en mode 7 (EXP-034), que
                // `Training` ne joue pas ; elle est vérifiée par `kickoff_trace.rs`.
                ("E", Some(cam), _) if Some(cam) == first_camera => {
                    training.hold_camera = true;
                    training.camera = camera_from(&f[4..]);
                }
                ("R", Some("P"), Some("1")) => {
                    training.target = foe;
                    match turn {
                        Some((ticks, "5" | "6")) => {
                            training.bout.loop_ticks = ticks;
                            training.tick();
                        }
                        _ => training.step(),
                    }
                    stepped = true;
                }
                ("K", _, _) => training.read_pad(Buttons::from_bits(hex(f[3]) as u16)),
                ("sA", _, _) => heard.push(SoundRequest::Stage(stage_sound(f[4]))),
                // Une case du pupitre de notre Robo (les cases jamais branchées ne sont pas
                // notées par la simulation).
                ("sR", Some("1"), _) => {
                    if let Some(sound) = RoboSound::from_case(f[4].parse().expect("case")) {
                        heard.push(SoundRequest::Play { robo: 0, sound });
                    }
                }
                ("sX", Some("RoboSeStop"), _) if f[4] == "1" => heard.push(SoundRequest::Stop {
                    robo: 0,
                    sound: RoboSound::from_case(f[5].parse().expect("case")).expect("case"),
                    fade: n(f[6]),
                }),
                ("sX", Some("StageSeStop"), _) => heard.push(SoundRequest::StageStop {
                    sound: stage_sound(f[5]),
                    fade: n(f[6]),
                }),
                // La musique arrêtée par le combat (pas les arrêts que `SoundBgmPlay` et
                // `PlaySoundA` font d'eux-mêmes, `0x02037180`, `0x02037130`).
                ("sN", _, _) if !["02037180", "02037130"].contains(&f[4]) => {
                    heard.push(SoundRequest::Music(Music::Stop { fade: n(f[3]) }))
                }
                // Une boîte aux lettres écrite par le script (relevé 23, ligne `X` : les 12 mots
                // de `S + 0x374`), traitée par le Robo à son pas suivant.
                ("X", _, _) => training.mailbox = mailbox_from(&f[3..15]),
                // Un Robo déplacé par le script (ligne `L` : sa nouvelle position).
                ("L", _, _) => {
                    let at = Vec3::from_raw([n(f[3]), n(f[4]), n(f[5])]);
                    training.mover.walker.position = at;
                    training.mover.vertical.y = at.y;
                }
                _ => {}
            }
        }
        // Le dernier tour du KO, s'il n'a pas fait de pas : son affichage, puis le verdict,
        // rendu au même tour que le jeu (après lui, le jeu quitte le combat).
        if let Some((ticks, "6")) = turn {
            if !stepped {
                training.bout.loop_ticks = ticks;
                training.tick();
            }
            assert_eq!(
                training.bout.phase,
                Phase::Over(Verdict::Loss),
                "{arena}, {scene} : verdict"
            );
            eprintln!("{arena}, {scene} : KO jusqu'au tour {ticks}, puis défaite, comme le jeu");
        }
        eprintln!(
            "{arena}, {scene} : {compared} tours identiques au jeu après la sortie, {arena_sounds} sons (arène, musique, notre pupitre)"
        );
        if listened {
            assert!(
                arena_sounds > 0,
                "{arena}, {scene} : aucun son de l'arène comparé"
            );
        }
        // Un film qui s'arrête à un écart connu peut être court (le tapis : 10 tours avant un
        // coup de l'IA adverse ; le muret de ce relevé est vérifié à part, `arena_motion.rs`).
        let minimum = if until.is_some() { 8 } else { 30 };
        assert!(
            compared > minimum,
            "{arena}, {scene} : trop peu de tours comparés"
        );
    }
}

/// Une case de la table des sons de l'arène, par son numéro.
fn stage_sound(case: &str) -> StageSound {
    match case {
        "0" => StageSound::Pose,
        "1" => StageSound::CursorMove,
        "2" => StageSound::Decide,
        "3" => StageSound::Cancel,
        "4" => StageSound::AlertTime,
        "5" => StageSound::CannonFire,
        "6" => StageSound::BreakBox,
        "7" => StageSound::Decor,
        other => panic!("case d'arène inconnue : {other}"),
    }
}

/// Le film a-t-il été relevé avec le micro (lignes `s…`, EXP-057) ?
fn file_has_sounds(lines: &[&Vec<&str>]) -> bool {
    lines.iter().any(|f| f[0].starts_with('s'))
}
