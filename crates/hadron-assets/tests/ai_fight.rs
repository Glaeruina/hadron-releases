//! Le juge de la sous-étape 10.4 (EXP-062) : le vrai combat de `stage001` contre l'IA du jeu
//! (`TF_01`, profil `cmd002`, puis d'autres profils échangés en mémoire), relevé par
//! `tools/bizhawk-lua/ai_launch.lua` (`HADRON_COMBAT=1`, `HADRON_PROFILE`).
//!
//! Notre simulation complète (le lancement, puis le combat de `Training`) rejoue le film tour
//! par tour : nos touches viennent des lignes `K` (lues en fin de tour, pour le suivant), celles
//! de l'adversaire sorti des lignes `AI` (les boutons de l'IA du jeu, passés à sa manette
//! imposée) ; le générateur est posé au début de chaque tour (avant l'IA tant que l'adversaire
//! est dans son dé, où notre IA tire comme la sienne ; après elle ensuite, notre IA ne se bat
//! pas encore). Dès qu'un Robo est passé au combat (sorti de son dé), chaque tour est comparé
//! au début du suivant : position, élan, direction de marche, regard, orientation du modèle,
//! état, horloge d'animation et PV, et le point de départ de sa bombe (lignes `J` du tour, si
//! le film en a).
//!
//! **Cliquet** : le combat n'est pas encore celui du jeu partout (l'adversaire gagne ses armes
//! une à une, ADR-0014) ; le test exige qu'il le reste au moins le nombre de tours de combat
//! noté pour chaque film ([`FILMS`]), et chaque palier de la 10.4 le relève.
//!
//! **Les mesures du cerveau** (10.4, palier 4) : à chaque tour où l'adversaire du jeu se bat
//! (`S + 2` = 3), les mesures de notre cerveau ([`Senses`]), prises sur notre monde au début du
//! tour, sont comparées à celles de son cerveau relevé (ligne `AI`) ; elles ont leur propre
//! cliquet, que reprennent ses menaces (balles vers lui, pods, bombes).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::{
    Demo, Loadout, OUR_BODY, Venue, load_body_poser, load_our_params, load_terrain,
};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::ai::Profile;
use hadron_sim::ai::charge::ChargeForecast;
use hadron_sim::ai::maneuvers::{Dodges, Evade, Move, NEVER};
use hadron_sim::ai::navigation::Route;
use hadron_sim::ai::senses::Senses;
use hadron_sim::ai::threats::Threats;
use hadron_sim::ai::waypoints::Survey;
use hadron_sim::training::Training;
use hadron_sim::training::launch::Launch;
use hadron_sim::{Buttons, Rand};

use crate::common::{Bytes, hex};
use crate::files::{repo_root, rom};

/// Les films du juge, et pour chacun, au moins : les tours de combat (deux Robos sortis)
/// identiques au jeu, les tours où les mesures du cerveau le sont, puis les tours (depuis le
/// début du film) où son relevé des repères l'est, et sa prédiction de l'attaque chargée.
const FILMS: [(&str, usize, usize, usize); 19] = [
    // `TF_01`, son profil `cmd002` : tout le film.
    ("launch_film_stage001_ai_combat.log", 843, 843, 1325),
    // Le même combat, profil `freHNG` (EXP-059 : le plus de code de l'IA exécuté) : bombe,
    // pods, attaque chargée.
    ("launch_film_stage001_ai_combat_freHNG.log", 905, 941, 1323),
    // Profil `cmd145` (EXP-059 : le seul à déclencher la Fusion pure) : Fusion, attaque
    // chargée, pods, bombe.
    ("launch_film_stage001_ai_combat_cmd145.log", 905, 906, 1326),
    // Les autres arènes (échangées en mémoire, `HADRON_ARENA`), profil `freHNG` : `stage015`, la
    // lave et les tapis.
    ("launch_film_stage015_ai_combat_freHNG.log", 899, 899, 1304),
    // `stage043`, l'acide ; `stage044`, l'acide et des repères portés par des plateformes.
    ("launch_film_stage043_ai_combat_freHNG.log", 524, 524, 929),
    ("launch_film_stage044_ai_combat_freHNG.log", 650, 650, 1062),
    // La scène « armes » (palier 4d2) : nos bombes et nos pods partent ; profil `freHNG`.
    ("launch_film_stage001_ai_armes_freHNG.log", 906, 942, 1324),
    // La même scène, profil de base `cmd002` (moins aérien) : une rencontre de pod.
    ("launch_film_stage001_ai_armes.log", 842, 842, 1324),
    // Le menu de pause (EXP-064) : « combat » avec quatre pauses (Continue, Bas tenu puis B,
    // Quit puis No puis Continue, Quit puis Yes) ; le combat quitté à la fin.
    ("launch_film_stage001_ai_pause.log", 554, 555, 1036),
    // L'arène de test (sans cube, graine 0), contre son profil `try001` (`ai_arena.lua`).
    ("arena_test_ai_combat.log", 907, 907, 909),
    // Clôture de la Phase 10 : la scène « charge » (notre attaque chargée souvent), profil
    // `dbg001` (réactions à 100 %, tir sauté, modes 1 de l'airdash et de la fuite, Fusion
    // pure) : son attaque chargée, nos balles dans son dé, ses esquives ; tout le film.
    (
        "launch_film_stage001_ai_charge_dbg001.log",
        1125,
        1126,
        1536,
    ),
    // `stage027` : le décor animé de genre 1, qui coupe des liaisons entre repères selon son
    // image (`AiCutWaypointLinksDecor1`) ; profil `freHNG`.
    ("launch_film_stage027_ai_combat_freHNG.log", 905, 938, 1270),
    // `stage035` : le décor animé de genre 2 (`AiCutWaypointLinksDecor2`) ; profil `freHNG`.
    ("launch_film_stage035_ai_combat_freHNG.log", 895, 896, 1319),
    // L'adversaire entier échangé (`HADRON_FOE=sub116`) : `UG_01`, `bomb036` et `pod039` (qui
    // se chargent, poids tirés au hasard), une phase de charge figée ; le jeu prend aussi
    // l'arène de sa fiche (`stage023`).
    (
        "launch_film_stage023_ai_combat_foe_sub116.log",
        905,
        906,
        1292,
    ),
    // Notre pistolet échangé (`HADRON_OUR_GUN=gun056`) : nos balles se dispersent en vol, et le
    // relevé des repères de l'IA en tire la dispersion.
    (
        "launch_film_stage001_ai_combat_gun_gun056.log",
        839,
        840,
        1320,
    ),
    // Des adversaires d'autres types de corps : `cmd006` (`FV_01`, type 1, le double saut).
    (
        "launch_film_stage001_ai_combat_foe_cmd006.log",
        886,
        887,
        1286,
    ),
    // `cmd025` (`LT_02`, type 2, la transformation).
    (
        "launch_film_stage001_ai_combat_foe_cmd025.log",
        902,
        903,
        1326,
    ),
    // Les démos de l'écran-titre (EXP-068, f-c2) : `SF_01` contre `MG_01` (profil `dem002`)
    // dans `stage014`, puis `LR_01` contre `TF_01` (`dem004`) dans `stage022` ; nos touches
    // rejouées, l'adversaire mené par l'IA, jusqu'au fondu de fin : tout le film. Démo 1 : le
    // relevé des repères s'écarte au tour 1 (une note du mode 1 : 25 contre 24 au jeu, le
    // temps de vol de notre `gun019` estimé d'un pas de trop), sans effet sur le combat.
    ("demo_btl01.log", 1271, 1271, 1),
    ("demo_btl02.log", 1367, 1367, 1369),
];

/// Un tour de boucle du film.
#[derive(Default)]
struct Tour<'a> {
    /// La ligne `AI` du tour (juste avant sa ligne `T`).
    ai: Option<&'a [&'a str]>,
    /// La phase du combat au début du tour (ligne `T`).
    phase: Option<i32>,
    /// Les deux Robos au début du tour (lignes `R;…;T`).
    start: Vec<&'a [&'a str]>,
    /// Nos touches tenues lues en fin de tour (ligne `K`), pour le tour suivant.
    read: Option<Buttons>,
    /// La bombe de chaque Robo à l'entrée de son `UpdateBomb` (lignes `J`), si relevée.
    bombs: [Option<&'a [&'a str]>; 2],
}

fn tours<'a>(lines: &'a [Vec<&'a str>], scene: &str) -> Vec<Tour<'a>> {
    let mut out: Vec<Tour> = Vec::new();
    let mut ai = None;
    for f in lines.iter().filter(|f| f.len() > 3 && f[1] == scene) {
        match f[0] {
            "AI" => ai = Some(&f[..]),
            "T" => out.push(Tour {
                ai: ai.take(),
                phase: f.get(4).and_then(|p| p.parse().ok()),
                ..Tour::default()
            }),
            "R" if f[3] == "T" => {
                if let Some(t) = out.last_mut() {
                    t.start.push(&f[5..]);
                }
            }
            "J" => {
                if let (Some(t), Ok(n @ 1..=2)) = (out.last_mut(), f[3].parse::<usize>()) {
                    t.bombs[n - 1].get_or_insert(&f[4..]);
                }
            }
            "K" => {
                if let Some(t) = out.last_mut() {
                    t.read = Some(Buttons::from_bits(hex(f[3]) as u16));
                }
            }
            _ => {}
        }
    }
    out
}

/// Ce qu'on compare d'un Robo.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    position: [i32; 3],
    velocity: [i32; 3],
    /// Direction de marche (`S + 0x94`), regard (`S + 0xF4`), orientation (`S + 0x104`).
    direction: [i32; 3],
    look: [i32; 3],
    rotation: [i32; 9],
    state: i32,
    /// L'horloge d'animation (`S + 0x5C`).
    clock: i32,
    hp: i32,
    /// Les actions possibles (`S + 0x2C`), que l'IA relit au tour suivant.
    show_flags: u16,
    /// Le point de départ de la bombe (`bombe + 0x3C`) ; `None` : non relevé.
    bomb_start: Option<[i32; 3]>,
    /// Le rouge de la lueur de l'attaque chargée (`s16 S + 0x1C`).
    charge_red: i16,
}

impl Seen {
    fn of_game(words: &[&str], bomb: Option<&[&str]>) -> Self {
        let b = Bytes::robo(words);
        Seen {
            position: b.vec(0x70).raw(),
            velocity: b.vec(0x7C).raw(),
            direction: b.vec(0x94).raw(),
            look: b.vec(0xF4).raw(),
            rotation: b.matrix(0x104).0,
            state: b.i32(0x48),
            clock: b.i32(0x5C),
            hp: b.i32(0x34),
            show_flags: b.u16(0x2C),
            bomb_start: bomb.map(|w| Bytes::die(w).vec(0x3C).raw()),
            charge_red: b.u16(0x1C) as i16,
        }
    }
}

#[test]
fn the_fight_follows_the_game() {
    let Some(rom) = rom() else { return };
    // `HADRON_FILM=<nom>` : ce film seul (pour explorer un nouveau relevé).
    let only = std::env::var("HADRON_FILM").ok();
    for (film, same_until, sensed_until, surveyed_until) in FILMS {
        if only.as_deref().is_some_and(|o| o != film) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(repo_root().join("traces").join(film)) else {
            eprintln!("traces/{film} absent : film sauté.");
            continue;
        };
        check_film(rom, film, &text, [same_until, sensed_until, surveyed_until]);
    }
}

fn check_film(
    rom: &hadron_rom::Rom,
    film: &str,
    text: &str,
    [same_until, sensed_until, surveyed_until]: [usize; 3],
) {
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    // La scène du film : « armes » (bombes et pods qui partent) ou « combat ».
    let scene = if film.contains("_ai_armes") {
        "armes"
    } else if film.contains("_ai_pause") {
        "pause"
    } else if film.contains("_ai_charge") {
        "charge"
    } else if film.starts_with("demo_") {
        "attente"
    } else {
        "combat"
    };
    let tours = tours(&lines, scene);
    // Les démos de l'écran-titre (`demo_btl01.log`, `demo_btl02.log`) : la ligne de rang 0 ou 1.
    let demo = film
        .strip_prefix("demo_btl0")
        .and_then(|rest| rest.get(..1)?.parse::<usize>().ok());
    let setup = match demo {
        Some(n) => Some(demo_setup(rom, n - 1)),
        None => fight_setup(rom, film, &lines, scene),
    };
    let Some((mut training, mut launch, profile)) = setup else {
        return;
    };
    // Les touches de notre Robo : dans les démos, celles du fichier enregistré
    // (`Replay::turn_input`), et non les lignes `K` : le combat ne lit alors plus rien du jeu
    // (f-c3) ; les lignes `K` ne servent qu'à vérifier la règle de lecture.
    let replay = demo.map(|n| {
        let line = hadron_assets::DemoLine::load(rom, n - 1).expect("ligne de la démo");
        hadron_assets::Replay::load(rom, &line.replay).expect("touches de la démo")
    });

    let mut fought = 0;
    let mut first_gap = None;
    // Les départs de bombe comparés (un Robo, un tour).
    let mut bombs_seen = 0;
    // Les tours où les mesures du cerveau sont identiques, jusqu'au premier écart.
    let (mut sensed, mut senses_gap) = (0, None);
    // Les directions d'airdash dangereuses comparées (une direction, un tour).
    let mut dangers = 0;
    // La boucle fermée : les tours où le combat ne lit plus rien du jeu, et ceux où notre
    // générateur au début du tour est celui du jeu (avant son IA).
    let (mut closed_turns, mut rand_same, mut rand_gap) = (0, 0, None);
    // Les démos : les tours joués avec les touches du fichier, vérifiées contre les lignes `K`.
    let mut replayed = 0;
    // Les tours où il est à terre (A au hasard) : boutons et générateur d'après l'IA comparés ;
    // parmi eux, ceux où une décision pas encore écrite a tiré en plus (le jeu en avance de
    // quelques tirages sur nous).
    let (mut downs, mut drawn_elsewhere, mut down_gap) = (0, 0, None);
    let (mut surveyed, mut survey_gap) = (0, None);
    // Les sondes d'esquive et les manœuvres 4 et 5 (palier 5b).
    let (mut probed, mut moved, mut moves_gap) = (0, 0, None);
    // La réaction aux balles (palier 5c) : son attente `+0x6C` (en boucle fermée : rien d'autre
    // ne l'écrit), les sauts d'esquive lancés et X appuyé.
    let (mut reacted, mut react_gap, mut dodged, mut pressed_x) = (0, None, 0, 0);
    // La navigation (palier 5d) : la route, en boucle fermée (rien d'autre ne l'écrit) ; les
    // repères choisis, les abandons, les pauses.
    let (mut routed, mut route_gap) = (0, None);
    // Choix d'un repère, passages au suivant, abandons (un repère remis au repos), pauses.
    let mut route_events = [0; 4];
    // Les menaces sur le chemin : les délais des examens repoussés (fiche + 5).
    let mut path_threats = 0;
    // Le saut et la croix (palier 5e) : les deux attentes (boucle fermée), A, la croix voulue
    // (sauf aux tours où R ou L partent : la bombe et le pod, palier 5f, la visent aussi).
    let (mut pressed, mut pad_gap, mut pad_seen) = (0, None, [0; 4]);
    // L'attaque chargée (5f1) : son délai en boucle fermée, X.
    let (mut charged, mut charge_gap, mut charge_seen) = (0, None, [0; 2]);
    // Le pod (5f2) : son délai et sa charge en boucle fermée, L.
    let (mut podded, mut pod_gap, mut pod_seen) = (0, None, [0; 3]);
    // La bombe (5f3) : son délai et sa charge en boucle fermée, R.
    let (mut bombed, mut bomb_gap, mut bomb_seen) = (0, None, [0; 3]);
    // Le pistolet (5f4) : son délai et la touche prédite en boucle fermée, B, le tir sauté.
    let (mut shot, mut gun_gap, mut gun_seen) = (0, None, [0; 3]);
    // La manette entière (5f5 : le toucher de la Fusion ; puis tous les boutons) et le
    // générateur après le cerveau.
    let (mut padded, mut whole_gap, mut touches, mut drawn_same) = (0, None, 0, 0);
    // Les menaces (balles vers lui, pods, bombes), quand il se bat.
    let (mut threatened, mut threat_gap, mut threat_seen) = (0, None, [0; 3]);
    let (mut forecasted, mut forecast_gap, mut would_hit) = (0, None, 0);
    // Balles en vol qui toucheraient le repère examiné, qui le manqueraient, tours où leur
    // dispersion a tiré dans le générateur.
    let mut bullets = [0; 2];
    // Le premier tour joué : celui de la première ligne AI. Sans lancement (l'arène de test),
    // la simulation part de la graine 0 du jeu, ouverture comprise : rien n'est pris au relevé.
    let first_tour = tours.iter().position(|t| t.ai.is_some()).unwrap_or(0);
    // La phase de chaque tour du combat (pause, départ, EXP-064) : les tours comparés, ceux en
    // pause ou en départ, le premier écart.
    let (mut phased, mut paused, mut phase_gap) = (0, 0, None);
    let no_launch = launch.is_none();
    for (k, tour) in tours.iter().enumerate() {
        let Some(ai) = tour.ai else { continue };
        if k < first_tour {
            continue;
        }
        // La boucle fermée (5g2) : dès que notre cerveau a pensé, le combat ne lit plus rien
        // du jeu : le générateur est suivi seul, l'adversaire piloté par notre IA. Avant, le
        // générateur du jeu au début du tour : avant son IA (la nôtre tire comme elle dans le
        // dé), ou après elle (notre IA ne se bat pas encore).
        // Le générateur est pris au relevé au premier tour, puis suivi seul : au début de
        // chaque tour, il doit valoir celui du jeu avant son IA.
        let closed = k > first_tour || no_launch;
        if closed {
            closed_turns += 1;
            if training.rand.state() == hex(ai[3]) {
                rand_same += 1;
            } else {
                // Le jeu en avance de n tirages sur nous (ou nous sur lui : −n).
                let (ours, game) = (training.rand.clone(), hex(ai[3]));
                let ahead = draws_between(ours.clone(), game)
                    .map(|n| n as i64)
                    .or_else(|| {
                        draws_between(Rand::from_seed(game), ours.state()).map(|n| -(n as i64))
                    });
                rand_gap.get_or_insert_with(|| {
                    format!(
                        "tour {k} (image {}) : jeu en avance de {ahead:?} tirages",
                        ai[2]
                    )
                });
            }
        } else {
            training.rand = Rand::from_seed(hex(ai[3]));
        }
        let before = training
            .mind
            .as_ref()
            .expect("esprit de l'adversaire")
            .clone();
        let maneuver_before = before.brain.combat.maneuver;
        let route_before = before.brain.combat.route;
        let pod_delay_before = before.brain.combat.delays.pod;
        let bomb_delay_before = before.brain.combat.delays.bomb;
        let gun_delay_before = before.brain.combat.delays.gun;
        let cooldowns_before = (
            before.brain.combat.threats.pod_cooldown,
            before.brain.combat.threats.bomb_cooldown,
        );
        let examined = before.surveys[1].scan;
        // Le tour : l'esprit de l'adversaire pense en tête (`Training::mind_step`), puis les pas.
        match &mut launch {
            Some(l) => l.tick(&mut training),
            None => {
                training.tick();
            }
        }
        let mind = training.mind.clone().expect("esprit de l'adversaire");
        let brain = mind.brain;
        let surveys = mind.surveys;
        let forecast = mind.forecasts[1];
        let thought = mind.thought;
        let rand = Rand::from_seed(mind.rand_after);
        if survey_gap.is_none() {
            let game = game_survey(ai);
            if surveys[1] == game {
                surveyed += 1;
                // Le repère examiné : une balle en vol le toucherait, le manquerait ; la
                // dispersion a tiré.
                match game.bullet_steps.get(examined) {
                    Some(n) if *n >= 0 => bullets[0] += 1,
                    Some(-1) => bullets[1] += 1,
                    _ => {}
                }
            } else {
                survey_gap = Some(format!(
                    "tour {k} (image {}) :{}",
                    ai[2],
                    survey_diff(&surveys[1], &game)
                ));
            }
        }
        // La prédiction de l'attaque chargée de l'adversaire, à chaque tour.
        if forecast_gap.is_none() {
            let game = game_forecast(ai);
            if forecast == game {
                forecasted += 1;
                would_hit += usize::from(game.would_hit);
            } else {
                forecast_gap = Some(format!(
                    "tour {k} (image {}) :\n  nous {forecast:?}\n  jeu  {game:?}",
                    ai[2]
                ));
            }
        }
        if let (Some((down, (pad, _))), None) = (thought, &down_gap) {
            let game_down = tours
                .get(k)
                .and_then(|t| t.start.get(1))
                .is_some_and(|w| Bytes::robo(w).u16(0x2A) & 0x100 != 0);
            if down || game_down {
                let game = (game_down, hex(ai[7 + 0x6EC / 4]) & 0xFFFF, hex(ai[4]));
                let ours = (down, u32::from(pad.bits()), rand.state());
                let behind = draws_between(rand.clone(), game.2);
                if (ours.0, ours.1) == (game.0, game.1) && behind.is_some() {
                    downs += 1;
                    drawn_elsewhere += usize::from(behind != Some(0));
                } else {
                    down_gap = Some(format!(
                        "tour {k} (image {}) : nous (à terre, boutons, générateur) {ours:x?}, jeu {game:x?}",
                        ai[2]
                    ));
                }
            }
        }
        if thought.is_some() && moves_gap.is_none() {
            let c = &brain.combat;
            let game = game_moves(ai);
            let a_hold = c.a_hold;
            let ours = (c.dodges, c.maneuver, a_hold, c.moving, c.evade);
            let dodges_same = c.dodges == game.0;
            probed += usize::from(dodges_same && c.dodges.steps.iter().any(|&n| n != NEVER));
            let in_move = |m: i32| matches!(m, 4 | 5);
            let moves_same = !(in_move(c.maneuver) || in_move(game.1))
                || (
                    ours.1,
                    ours.2,
                    ours.3.target,
                    ours.3.distance,
                    ours.3.follow_shot,
                ) == (
                    game.1,
                    game.2,
                    game.3.target,
                    game.3.distance,
                    game.3.follow_shot,
                );
            moved += usize::from(in_move(c.maneuver) && moves_same);
            if !dodges_same || !moves_same {
                moves_gap = Some(format!(
                    "tour {k} (image {}) :
  nous {ours:?}
  jeu  {game:?}",
                    ai[2]
                ));
            }
        }
        if thought.is_some() && route_gap.is_none() {
            let (ours, game) = (brain.combat.route, game_route(ai));
            let t = brain.combat.threats;
            let cooldowns = (t.pod_cooldown, t.bomb_cooldown);
            let game_cooldowns = (hex(ai[7 + 0x608 / 4]) as i32, hex(ai[7 + 0x5F8 / 4]) as i32);
            // Le saut (palier 5e) repose un délai écoulé (`commander + 0x340`) après une menace.
            let scan = profile.threat_scan_steps;
            let jump = |o: i32, g: i32| o == g || (o < 1 && g == scan);
            let path = profile.threat_scan_steps + 5;
            let cooldowns_same =
                jump(cooldowns.0, game_cooldowns.0) && jump(cooldowns.1, game_cooldowns.1);
            if ours == game && cooldowns_same {
                path_threats +=
                    usize::from(cooldowns == (path, path) && cooldowns_before != (path, path));
                routed += 1;
                let b = route_before;
                route_events[0] += usize::from(ours.hops > b.hops);
                route_events[1] += usize::from(ours.hops == b.hops && ours.at != b.at);
                route_events[2] += ours.rest.iter().filter(|&&r| r == 1).count();
                route_events[3] += usize::from(ours.hops == 0 && b.hops > 0);
            } else {
                route_gap = Some(format!(
                    "tour {k} (image {}) :{}
  délais des examens (pods, bombes) : nous {cooldowns:?}, jeu {game_cooldowns:?}",
                    ai[2],
                    route_diff(&ours, &game)
                ));
            }
        }
        if let (Some((_, (pad, _))), None) = (thought, &pad_gap) {
            let c = &brain.combat;
            let word = |off: usize| hex(ai[7 + off / 4]) as i32;
            let game_buttons = word(0x6EC) & 0xFFFF;
            let game_dpad = word(0x5BC) & 0xFFFF;
            let (aimed, jump_shot) = (false, false);
            // Les boutons rendus (à terre, A au hasard les remplace).
            let ours = (c.jump_wait, c.air_press_wait, pad.bits() & 1, c.wish_dpad);
            let game = (
                word(0x58),
                word(0x5C),
                (game_buttons & 1) as u16,
                game_dpad as u16,
            );
            if (ours.0, ours.1) == (game.0, game.1)
                && (jump_shot || ours.2 == game.2)
                && (aimed || ours.3 == game.3)
            {
                pressed += 1;
                pad_seen[0] += usize::from(ours.2 != 0);
                pad_seen[1] += usize::from(ours.3 != 0 && !aimed);
                pad_seen[2] += usize::from(aimed || jump_shot);
                pad_seen[3] += usize::from(c.maneuver == 2 && maneuver_before != 2);
            } else {
                pad_gap = Some(format!(
                    "tour {k} (image {}) : (attente du saut, du second appui, A, croix), manœuvre {} (avant {maneuver_before}), A tenu {}
  nous {ours:x?}
  jeu  {game:x?} (manœuvre {}, A tenu {})",
                    ai[2],
                    c.maneuver,
                    c.a_hold,
                    word(0x5A8),
                    word(0x5C0)
                ));
            }
        }
        if let (Some((_, (pad, _))), None) = (thought, &charge_gap) {
            let word = |off: usize| hex(ai[7 + off / 4]) as i32;
            let ours = (brain.combat.delays.charge, pad.contains(Buttons::X));
            let game = (word(0x54), word(0x6EC) & 0x400 != 0);
            if ours == game {
                charged += 1;
                charge_seen[0] += usize::from(ours.1);
                charge_seen[1] += usize::from(ours.0 == profile.charge_delay);
            } else {
                charge_gap = Some(format!(
                    "tour {k} (image {}) : (délai, X) nous {ours:?}, jeu {game:?}",
                    ai[2]
                ));
            }
        }
        if let (Some((_, (pad, touch))), None) = (thought, &whole_gap) {
            let word = |off: usize| hex(ai[7 + off / 4]);
            let ours = (pad.bits(), touch);
            let game = ((word(0x6EC) & 0xFFFF) as u16, word(0x6F0) != 0);
            if ours == game {
                padded += 1;
                touches += usize::from(touch);
                drawn_same += usize::from(rand.state() == hex(ai[4]));
            } else {
                whole_gap = Some(format!(
                    "tour {k} (image {}) : (boutons, toucher) nous {ours:x?}, jeu {game:x?}",
                    ai[2]
                ));
            }
        }
        if let (Some((_, (pad, _))), None) = (thought, &gun_gap) {
            let word = |off: usize| hex(ai[7 + off / 4]) as i32;
            let c = &brain.combat;
            let ours = (
                c.delays.gun,
                c.shot_hit_steps,
                pad.contains(Buttons::B),
                c.maneuver == 6,
            );
            let game = (
                word(0x60),
                word(0x30),
                word(0x6EC) & 2 != 0,
                word(0x5A8) == 6,
            );
            if ours == game {
                shot += 1;
                gun_seen[0] += usize::from(ours.2);
                gun_seen[1] += usize::from(ours.3 && maneuver_before != 6);
                gun_seen[2] += usize::from(ours.0 > 0 && ours.0 != gun_delay_before - 1);
            } else {
                gun_gap = Some(format!(
                    "tour {k} (image {}) : (délai, touche prédite, B, manœuvre 6) nous {ours:?}, jeu {game:?}",
                    ai[2]
                ));
            }
        }
        if let (Some((_, (pad, _))), None) = (thought, &bomb_gap) {
            let word = |off: usize| hex(ai[7 + off / 4]) as i32;
            let c = &brain.combat;
            let ours = (c.delays.bomb, c.bomb_hold, pad.contains(Buttons::R));
            let game = (word(0x64), word(0x5F4), word(0x6EC) & 0x100 != 0);
            if ours == game {
                bombed += 1;
                bomb_seen[0] += usize::from(ours.2);
                bomb_seen[1] += usize::from(ours.1 > 0);
                bomb_seen[2] += usize::from(ours.0 > 0 && ours.0 != bomb_delay_before - 1);
            } else {
                bomb_gap = Some(format!(
                    "tour {k} (image {}) : (délai, charge, R) nous {ours:?}, jeu {game:?}",
                    ai[2]
                ));
            }
        }
        if let (Some((_, (pad, _))), None) = (thought, &pod_gap) {
            let word = |off: usize| hex(ai[7 + off / 4]) as i32;
            let c = &brain.combat;
            let ours = (c.delays.pod, c.pod_hold, pad.contains(Buttons::L));
            let game = (word(0x68), word(0x604), word(0x6EC) & 0x200 != 0);
            if ours == game {
                podded += 1;
                pod_seen[0] += usize::from(ours.2);
                pod_seen[1] += usize::from(ours.1 > 0);
                pod_seen[2] += usize::from(ours.0 > 0 && ours.0 != pod_delay_before - 1);
            } else {
                pod_gap = Some(format!(
                    "tour {k} (image {}) : (délai, charge, L) nous {ours:?}, jeu {game:?}",
                    ai[2]
                ));
            }
        }
        if thought.is_some() && react_gap.is_none() {
            let c = &brain.combat;
            let word = |off: usize| hex(ai[7 + off / 4]) as i32;
            let game_x = word(0x6EC) & 0x400 != 0;
            // Les boutons rendus : X (la réaction aux balles, l'attaque chargée) ne laisse que lui.
            let ours_x = thought.is_some_and(|(_, (pad, _))| pad.contains(Buttons::X));
            // Le saut (`AiJumpButtonStep`) lance aussi la manœuvre 2, mais sans balle à esquiver.
            let started = |m: i32, dodge: bool| m == 2 && dodge && maneuver_before != 2;
            let ours = (
                c.bullet_react_wait,
                c.maneuver,
                c.a_hold,
                c.bullet_dodge,
                c.moving.shot_after,
            );
            let game = (
                word(0x6C),
                word(0x5A8),
                word(0x5C0),
                word(0x5E8) != 0,
                word(0x5EC),
            );
            let dodge = started(ours.1, ours.3) || started(game.1, game.3);
            if ours.0 == game.0 && (!dodge || ours == game) && ours_x == game_x {
                reacted += 1;
                dodged += usize::from(dodge);
                pressed_x += usize::from(ours_x);
            } else {
                react_gap = Some(format!(
                    "tour {k} (image {}) : (attente, manœuvre, A tenu, balle, tir qui suit), X
  nous {ours:?} {ours_x}
  jeu  {game:?} {game_x}",
                    ai[2]
                ));
            }
        }
        let senses = brain.combat.senses;
        if thought.is_some() && senses_gap.is_none() {
            let game = game_senses(ai);
            if senses == game {
                sensed += 1;
                dangers += game.airdash_dirs_damage.iter().filter(|&&d| d).count();
            } else {
                senses_gap = Some(format!(
                    "tour {k} (image {}) :
  nous {senses:?}
  jeu  {game:?}",
                    ai[2]
                ));
            }
        }
        if thought.is_some() && threat_gap.is_none() {
            let game = game_threats(ai);
            let c = &brain.combat;
            let ours = (
                Threats {
                    bomb_cooldown: 0,
                    pod_cooldown: 0,
                    ..c.threats
                },
                c.bullet_hit_steps,
            );
            {
                if ours == game {
                    threatened += 1;
                    threat_seen[0] += usize::from(game.1 >= 0);
                    threat_seen[1] += usize::from(game.0.pod_min < 0x7FFFF);
                    threat_seen[2] += usize::from(game.0.bomb_min < 0x7FFFF);
                } else {
                    threat_gap = Some(format!(
                        "tour {k} (image {}) :
  nous {ours:?}
  jeu  {game:?}",
                        ai[2]
                    ));
                }
            }
        }
        if launch.as_ref().is_some_and(Launch::done) {
            launch = None;
        }
        let read = tour.read.unwrap_or(Buttons::NONE);
        let (held, touched) = match &replay {
            Some(replay) => {
                let (held, touched) = replay.turn_input(k);
                if tour.read.is_some() {
                    replayed += 1;
                    assert_eq!(held, read, "{film}, tour {k} : touches enregistrées");
                }
                (held, touched)
            }
            None => (read, false),
        };
        training.read_input(held, touched);

        // La phase au début du tour suivant (après le lancement et l'ouverture : phases 0 à 4,
        // jugées ailleurs).
        if let (None, None, Some(game)) = (
            &launch,
            &phase_gap,
            tours.get(k + 1).and_then(|n| n.phase).filter(|&p| p >= 5),
        ) && let Some(ours) = phase_code(training.bout.phase)
        {
            if ours == game {
                phased += 1;
                paused += usize::from(matches!(ours, 9 | 18));
            } else {
                phase_gap = Some(format!(
                    "tour {k} (image {}) : nous {ours}, jeu {game}",
                    ai[2]
                ));
            }
        }

        // Chaque Robo passé au combat : ce tour contre le début du suivant.
        let Some(next) = tours.get(k + 1).filter(|n| n.start.len() == 2) else {
            continue;
        };
        for (i, who) in ["notre Robo", "l'adversaire"].into_iter().enumerate() {
            if !launch.as_ref().is_none_or(|l| l.released(i)) {
                continue;
            }
            let game = Seen::of_game(next.start[i], tour.bombs[i]);
            let mut ours = if i == 0 {
                seen_ours(&training)
            } else {
                seen_foe(&training)
            };
            match game.bomb_start {
                None => ours.bomb_start = None,
                Some(_) => bombs_seen += 1,
            }
            if ours != game {
                first_gap = Some(format!(
                    "{who}, tour {k} (image {}, {fought} tours de combat) :
  nous {ours:?}
  jeu  {game:?}",
                    ai[2]
                ));
                break;
            }
        }
        if first_gap.is_some() {
            break;
        }
        let both_out = next.start.iter().all(|w| Bytes::robo(w).u8(2) == 3);
        if both_out && launch.is_none() {
            fought += 1;
        }
    }
    eprintln!(
        "{film} : combat identique au jeu sur {fought} tours ({bombs_seen} départs de bombe comparés) ; premier écart : {}",
        first_gap.as_deref().unwrap_or("aucun")
    );
    eprintln!(
        "{film} : mesures du cerveau identiques sur {sensed} tours ({dangers} directions d'airdash dangereuses) ; premier écart : {}",
        senses_gap.as_deref().unwrap_or("aucun")
    );
    eprintln!(
        "{film} : phase identique au jeu sur {phased} tours ({paused} en pause ou en départ) ; premier écart : {}",
        phase_gap.as_deref().unwrap_or("aucun")
    );
    assert!(phase_gap.is_none(), "{film} : phase, écart");
    assert!(
        fought >= same_until,
        "{film} : combat identique sur {fought} tours seulement (cliquet : {same_until})"
    );
    eprintln!(
        "{film} : relevé des repères identique sur {surveyed} tours (balles en vol : {} touchent, {} manquent) ; premier écart : {}",
        bullets[0],
        bullets[1],
        survey_gap.as_deref().unwrap_or("aucun")
    );
    eprintln!(
        "{film} : prédiction de l'attaque chargée identique sur {forecasted} tours ({would_hit} touches prévues) ; premier écart : {}",
        forecast_gap.as_deref().unwrap_or("aucun")
    );
    assert!(
        surveyed >= surveyed_until,
        "{film} : relevé identique sur {surveyed} tours seulement (cliquet : {surveyed_until})"
    );
    eprintln!(
        "{film} : menaces identiques sur {threatened} tours (balles qui toucheraient : {}, pods : {}, bombes : {}) ; premier écart : {}",
        threat_seen[0],
        threat_seen[1],
        threat_seen[2],
        threat_gap.as_deref().unwrap_or("aucun")
    );
    eprintln!(
        "{film} : à terre, boutons et générateur identiques sur {downs} tours (dont {drawn_elsewhere} où une décision pas encore écrite a tiré) ; premier écart : {}",
        down_gap.as_deref().unwrap_or("aucun")
    );
    assert!(down_gap.is_none(), "{film} : à terre, écart");
    eprintln!(
        "{film} : sondes d'esquive et manœuvres 4 et 5 identiques ({probed} tours de sondes utiles, {moved} tours de manœuvre) ; premier écart : {}",
        moves_gap.as_deref().unwrap_or("aucun")
    );
    assert!(
        moves_gap.is_none(),
        "{film} : sondes d'esquive et manœuvres, écart"
    );
    eprintln!(
        "{film} : réaction aux balles identique sur {reacted} tours ({dodged} sauts d'esquive, {pressed_x} X) ; premier écart : {}",
        react_gap.as_deref().unwrap_or("aucun")
    );
    assert!(react_gap.is_none(), "{film} : réaction aux balles, écart");
    eprintln!(
        "{film} : attaque chargée identique sur {charged} tours ({} X, {} tours où le délai vient d'être reposé) ; premier écart : {}",
        charge_seen[0],
        charge_seen[1],
        charge_gap.as_deref().unwrap_or("aucun")
    );
    assert!(charge_gap.is_none(), "{film} : attaque chargée, écart");
    eprintln!(
        "{film} : boucle fermée sur {closed_turns} tours (générateur au début du tour identique au jeu sur {rand_same} ; {replayed} lectures des touches enregistrées) ; premier écart : {}",
        rand_gap.as_deref().unwrap_or("aucun")
    );
    assert_eq!(
        rand_same, closed_turns,
        "{film} : générateur de la boucle fermée, écart"
    );
    eprintln!(
        "{film} : manette entière identique sur {padded} tours ({touches} touchers ; générateur identique après le cerveau sur {drawn_same}) ; premier écart : {}",
        whole_gap.as_deref().unwrap_or("aucun")
    );
    assert!(whole_gap.is_none(), "{film} : manette, écart");
    assert_eq!(
        drawn_same, padded,
        "{film} : générateur après le cerveau, écart"
    );
    eprintln!(
        "{film} : pistolet identique sur {shot} tours ({} tours avec B, {} tirs sautés, {} décisions) ; premier écart : {}",
        gun_seen[0],
        gun_seen[1],
        gun_seen[2],
        gun_gap.as_deref().unwrap_or("aucun")
    );
    assert!(gun_gap.is_none(), "{film} : pistolet, écart");
    eprintln!(
        "{film} : bombe identique sur {bombed} tours ({} tours avec R, {} tours de charge, {} décisions) ; premier écart : {}",
        bomb_seen[0],
        bomb_seen[1],
        bomb_seen[2],
        bomb_gap.as_deref().unwrap_or("aucun")
    );
    assert!(bomb_gap.is_none(), "{film} : bombe, écart");
    eprintln!(
        "{film} : pod identique sur {podded} tours ({} tours avec L, {} tours de charge, {} décisions) ; premier écart : {}",
        pod_seen[0],
        pod_seen[1],
        pod_seen[2],
        pod_gap.as_deref().unwrap_or("aucun")
    );
    assert!(pod_gap.is_none(), "{film} : pod, écart");
    eprintln!(
        "{film} : saut et croix identiques sur {pressed} tours (A sur {}, croix sur {}, {} tours laissés à d'autres décisions, {} sauts lancés) ; premier écart : {}",
        pad_seen[0],
        pad_seen[1],
        pad_seen[2],
        pad_seen[3],
        pad_gap.as_deref().unwrap_or("aucun")
    );
    assert!(pad_gap.is_none(), "{film} : saut et croix, écart");
    eprintln!(
        "{film} : route identique sur {routed} tours ({} choix, {} passages au suivant, {} repères remis au repos, {} pauses, {} menaces sur le chemin) ; premier écart : {}",
        route_events[0],
        route_events[1],
        route_events[2],
        route_events[3],
        path_threats,
        route_gap.as_deref().unwrap_or("aucun")
    );
    assert!(route_gap.is_none(), "{film} : route, écart");
    assert!(
        forecasted >= surveyed_until,
        "{film} : prédiction identique sur {forecasted} tours seulement (cliquet : {surveyed_until})"
    );
    assert!(
        threatened >= sensed_until,
        "{film} : menaces identiques sur {threatened} tours seulement (cliquet : {sensed_until})"
    );
    assert!(
        sensed >= sensed_until,
        "{film} : mesures identiques sur {sensed} tours seulement (cliquet : {sensed_until})"
    );
}

/// Le combat d'un film du vrai combat ou de l'arène de test, prêt à jouer : l'esprit de
/// l'adversaire, le lancement s'il y en a un, le profil de son IA ; `None` : la sauvegarde
/// qui donne notre saleté manque.
fn fight_setup(
    rom: &hadron_rom::Rom,
    film: &str,
    lines: &[Vec<&str>],
    scene: &str,
) -> Option<(Training, Option<Launch>, Profile)> {
    // Le profil de l'adversaire : celui que le relevé impose (« #;scène;image;profil;a>b »),
    // sinon celui de `TF_01`. Il mène aussi son lancement (notre IA y est celle du jeu).
    // L'adversaire entier échangé (`HADRON_FOE`) : « #;scène;image;pièces;profil;corps;
    // pistolet;bombe;pod;jambes », lus dans la fiche de match ; il prend aussi le profil.
    let gear = lines
        .iter()
        .find(|f| f.len() > 9 && f[0] == "#" && f[3] == "pièces")
        .map(|f| (f[4], f[5], [f[6], f[7], f[8], f[9]]));
    let profile = lines
        .iter()
        .find(|f| f.len() > 4 && f[0] == "#" && f[3] == "profil")
        .and_then(|f| f[4].split('>').nth(1))
        .or(gear.map(|(profile, ..)| profile))
        .unwrap_or(if film.starts_with("arena_test") {
            "try001"
        } else {
            "cmd002"
        });

    // Le vrai combat, comme le client : notre SP_07 en pièces standard (EXP-058), l'arène et
    // ce qui y bouge, puis le lancement. L'arène est celle du nom du film ; le relevé n'échange
    // qu'elle : l'adversaire reste celui du vrai combat de `stage001` (`TF_01`).
    // L'arène de test : celle du garage, sans lancement.
    let arena = if film.starts_with("arena_test") {
        "garage"
    } else {
        film.strip_prefix("launch_film_")
            .and_then(|rest| rest.split("_ai").next())
            .expect("arène dans le nom du film")
    };
    let venue = match arena {
        "garage" => Venue::garage(),
        "stage001" => Venue::real(),
        _ => {
            let real = Venue::real();
            Venue {
                foe_body: real.foe_body,
                foe_profile: real.foe_profile,
                foe_parts: real.foe_parts,
                foe_legs: real.foe_legs,
                ..Venue::load(rom, arena).expect("affiche de l'arène")
            }
        }
    };
    let venue = match gear {
        Some((profile, body, [gun, bomb, pod, legs])) => Venue {
            foe_body: body.to_owned(),
            foe_profile: profile.to_owned(),
            foe_gear: Some(Loadout {
                body: body.to_owned(),
                gun: gun.to_owned(),
                bomb: bomb.to_owned(),
                pod: pod.to_owned(),
                legs: legs.to_owned(),
            }),
            ..venue
        },
        None => venue,
    };
    // L'arène que la fiche de match a reçue (10ᵉ champ de « pièces ») : celle du nom du film.
    if let Some(f) = lines
        .iter()
        .find(|f| f.len() > 10 && f[0] == "#" && f[3] == "pièces")
    {
        assert_eq!(f[10], venue.name, "{film} : arène chargée par le jeu");
    }
    // Nos pièces, si le relevé les a changées (« #;scène;image;nos pièces;corps;pistolet;… »).
    let loadout = lines
        .iter()
        .find(|f| f.len() > 8 && f[0] == "#" && f[3] == "nos pièces")
        .map_or_else(
            || Loadout::new(OUR_BODY),
            |f| Loadout {
                body: f[4].to_owned(),
                gun: f[5].to_owned(),
                bomb: f[6].to_owned(),
                pod: f[7].to_owned(),
                legs: f[8].to_owned(),
            },
        );
    let params = load_our_params(rom, &venue, &loadout).expect("réglages");
    let terrain = load_terrain(rom, &venue, OUR_BODY).expect("collisions");
    let motion =
        hadron_assets::load_arena_motion(rom, &venue.model, venue.belt_speed, &terrain.world)
            .expect("ce qui bouge");
    let gun_model = hadron_assets::gun_model_path(rom, &loadout.gun).expect("pistolet");
    let poser = load_body_poser(rom, OUR_BODY, &gun_model).expect("pose");
    let mut training = params
        .duel()
        .with_terrain(Arc::new(terrain))
        .with_arena(motion)
        .with_poser(Arc::new(poser));
    // Notre saleté de départ : celle de la sauvegarde (EXP-063, EXP-066).
    crate::common::apply_save_dirt(rom, &mut training, &loadout)?;
    // L'apparition du canon du film : celle qu'impose le relevé (« #;combat;image;intro a -> b »),
    // sinon le « pop » (0), le seul que le jeu ait tiré dans nos relevés.
    let intro = lines
        .iter()
        .filter(|f| f.len() > 3 && f[0] == "#" && f[1] == scene)
        .find_map(|f| {
            f[3].strip_prefix("intro ")?
                .split(" -> ")
                .nth(1)?
                .parse()
                .ok()
        })
        .unwrap_or(0);
    let profile = hadron_assets::load_ai_profile(rom, profile).expect("profil");
    // Les réglages de l'attaque chargée de l'adversaire (sa fiche de corps), pour la prédiction
    // de son cerveau.
    let foe_charge =
        hadron_assets::load_charge_params(rom, &hadron_assets::body_sheet(&venue.foe_body), 0)
            .expect("attaque chargée de l'adversaire");
    // Avec un lancement, il crée l'esprit de l'adversaire ; sans (l'arène de test), comme le
    // client, l'esprit du profil de l'affiche.
    let launch = match venue.launch {
        Some(_) => {
            let mut data = hadron_assets::load_launch(rom, &venue, OUR_BODY)
                .expect("lancement")
                .with_cannon_intro(Some(intro));
            data.foe_profile = Some(profile);
            data.foe_charge = Some(foe_charge);
            Some(Launch::start(Arc::new(data), &mut training))
        }
        None => {
            training.mind = Some(hadron_sim::training::mind::FoeMind::new(
                profile,
                Some(foe_charge),
            ));
            let intro = hadron_assets::load_intro_path(rom, venue.intro.as_deref().expect("intro"))
                .expect("trajet de l'intro");
            training.open_without_launch(Some(Arc::new(intro)));
            None
        }
    };
    Some((training, launch, profile))
}

/// Le combat d'une démo de l'écran-titre (EXP-068, f-c2), monté par [`Demo`] comme le jeu en
/// mode 9 : ni lancement ni sauvegarde ; l'adversaire mené par le profil de sa fiche.
fn demo_setup(rom: &hadron_rom::Rom, rank: usize) -> (Training, Option<Launch>, Profile) {
    let demo = Demo::load(rom, rank).expect("démo");
    let training = demo.start(rom).expect("combat de la démo");
    let profile = hadron_assets::load_ai_profile(rom, &demo.line.foe).expect("profil");
    (training, None, profile)
}

/// Les mesures du cerveau de l'adversaire relevées (ligne `AI` : le cerveau 1 dès le mot 7).
/// Le numéro de phase du jeu (`Bout + 0x34`) ; `None` : le combat est fini.
fn phase_code(phase: hadron_sim::bout::Phase) -> Option<i32> {
    use hadron_sim::bout::Phase;
    Some(match phase {
        Phase::Fight => 5,
        Phase::Ko { .. } => 6,
        Phase::TimeUp { .. } => 7,
        Phase::Scene { robo } => 16 + robo as i32,
        Phase::Pause => 0x12,
        // Le résultat rangé à la fin du départ : 8 (phase 9), 9 (0xA), 10 (0xB).
        Phase::Leaving { result } => result + 1,
        Phase::Over(_) | Phase::Left { .. } => return None,
    })
}

fn game_senses(ai: &[&str]) -> Senses {
    let word = |off: usize| hex(ai[7 + off / 4]) as i32;
    Senses {
        soul_situation: word(0x08),
        foe_motion: word(0x0C),
        foe_motion_count: word(0x10),
        stop_point: Vec3::from_raw([word(0x14), word(0x18), word(0x1C)]),
        airborne: word(0x20) != 0,
        damage_floor_ahead: word(0x24) != 0,
        foe_flat_distance: Fx32::from_raw(word(0x28)),
        foe_in_sight: word(0x2C) != 0,
        airdash_dirs_damage: std::array::from_fn(|i| word(0x34 + 4 * i) != 0),
    }
}

/// Le nombre de tirages qui mènent de `rand` à l'état `to` (au plus 16) ; `None` : aucun.
fn draws_between(mut rand: Rand, to: u32) -> Option<usize> {
    (0..=16).find(|_| {
        let reached = rand.state() == to;
        rand.draw(1);
        reached
    })
}

/// Les manœuvres relevées dans le cerveau de l'adversaire (`+0x5A8` à `+0x6B8`).
fn game_moves(ai: &[&str]) -> (Dodges, i32, i32, Move, Evade) {
    let word = |off: usize| hex(ai[7 + off / 4]) as i32;
    let vec = |off: usize| Vec3::from_raw([word(off), word(off + 4), word(off + 8)]);
    let dodges = Dodges {
        dirs: std::array::from_fn(|i| vec(0x640 + 12 * i)),
        free: std::array::from_fn(|i| Fx32::from_raw(word(0x67C + 4 * i))),
        steps: std::array::from_fn(|i| word(0x690 + 4 * i)),
    };
    let moving = Move {
        steer: [word(0x5C4), word(0x5C8)],
        angle: word(0x5CC) as i16,
        target: (word(0x5D0), vec(0x5D4)),
        distance: word(0x5E0),
        follow_shot: word(0x5E4),
        shot_after: word(0x5EC),
    };
    let evade = Evade {
        index: word(0x6A4),
        dir: vec(0x6A8),
        tried_jump: word(0x6B4) != 0,
        tried_x: word(0x6B8) != 0,
    };
    (dodges, word(0x5A8), word(0x5C0), moving, evade)
}

/// La route du cerveau de l'adversaire (ligne `AI`, `+0x418` à `+0x5B8`).
fn game_route(ai: &[&str]) -> Route {
    let word = |off: usize| hex(ai[7 + off / 4]) as i32;
    Route {
        at: word(0x518),
        goal: word(0x51C),
        next: std::array::from_fn(|i| word(0x520 + 4 * i)),
        hops: word(0x5A4),
        target: Vec3::from_raw([word(0x5B0), word(0x5B4), word(0x5B8)]),
        rest: std::array::from_fn(|i| word(0x418 + 4 * i)),
        values: std::array::from_fn(|i| word(0x498 + 4 * i)),
        // Une marque à nous, déjà reportée sur la note (`FoeMind::step`).
        score_clobbered: false,
    }
}

/// Les champs de la route qui diffèrent.
fn route_diff(ours: &Route, game: &Route) -> String {
    let mut out = String::new();
    let mut field = |name: &str, a: String, b: String| {
        if a != b {
            out += &format!(
                "
  {name} :
    nous {a}
    jeu  {b}"
            );
        }
    };
    field(
        "at, goal, hops",
        format!("{:?}", (ours.at, ours.goal, ours.hops)),
        format!("{:?}", (game.at, game.goal, game.hops)),
    );
    field(
        "next",
        format!("{:?}", ours.next),
        format!("{:?}", game.next),
    );
    field(
        "target",
        format!("{:?}", ours.target.raw()),
        format!("{:?}", game.target.raw()),
    );
    field(
        "rest",
        format!("{:?}", ours.rest),
        format!("{:?}", game.rest),
    );
    field(
        "values",
        format!("{:?}", ours.values),
        format!("{:?}", game.values),
    );
    out
}

/// Notre Robo, comme le compare le test (pour le message d'écart).
fn seen_ours(training: &hadron_sim::training::Training) -> Seen {
    let bomb = training.armament.as_ref().and_then(|a| a.bomb.as_ref());
    Seen {
        position: training.mover.walker.position.raw(),
        velocity: training.mover.walker.velocity.raw(),
        direction: training.mover.walker.direction.raw(),
        look: training.animator.look.raw(),
        rotation: training.animator.rotation,
        state: training.animator.state,
        clock: training.animator.clock,
        hp: training.health.hp,
        show_flags: training.mover.show_flags,
        bomb_start: bomb.map(|b| b.bomb.start.raw()),
        charge_red: training.charge_red,
    }
}

/// L'adversaire, comme le compare le test.
fn seen_foe(training: &hadron_sim::training::Training) -> Seen {
    let foe = training.foe.as_ref().expect("adversaire");
    Seen {
        position: foe.mover.walker.position.raw(),
        velocity: foe.mover.walker.velocity.raw(),
        direction: foe.mover.walker.direction.raw(),
        look: foe.animator.look.raw(),
        rotation: foe.animator.rotation,
        state: foe.animator.state,
        clock: foe.animator.clock,
        hp: foe.health.hp,
        show_flags: foe.mover.show_flags,
        bomb_start: foe.bomb.as_ref().map(|b| b.bomb.start.raw()),
        charge_red: foe.charge_red,
    }
}

/// Le relevé des repères du cerveau de l'adversaire (ligne `AI`, `+0x70` à `+0x217`).
fn game_survey(ai: &[&str]) -> Survey {
    let word = |off: usize| hex(ai[7 + off / 4]) as i32;
    let vec = |off: usize| Vec3::from_raw([word(off), word(off + 4), word(off + 8)]);
    Survey {
        scan: word(0x70) as usize,
        scan_done: word(0x74) != 0,
        distances: std::array::from_fn(|i| Fx32::from_raw(word(0x78 + 4 * i))),
        blocked: std::array::from_fn(|i| word(0xF8 + 4 * i) != 0),
        foe_on_path: std::array::from_fn(|i| word(0x178 + 4 * i) != 0),
        nearest: word(0x1F8),
        nearest_point: vec(0x1FC),
        escape: word(0x208),
        escape_point: vec(0x20C),
        bullet_steps: std::array::from_fn(|i| word(0x218 + 4 * i)),
        scores: std::array::from_fn(|m| std::array::from_fn(|i| word(0x298 + 0x80 * m + 4 * i))),
    }
}

/// Les champs du relevé qui diffèrent, un par ligne (nous, puis le jeu).
fn survey_diff(ours: &Survey, game: &Survey) -> String {
    let mut out = String::new();
    let mut field = |name: &str, a: String, b: String| {
        if a != b {
            out += &format!("\n  {name} :\n    nous {a}\n    jeu  {b}");
        }
    };
    let raw = |d: &[Fx32; 32]| format!("{:?}", d.map(|d| d.raw()));
    field("distances", raw(&ours.distances), raw(&game.distances));
    field(
        "blocked",
        format!("{:?}", ours.blocked),
        format!("{:?}", game.blocked),
    );
    field(
        "foe_on_path",
        format!("{:?}", ours.foe_on_path),
        format!("{:?}", game.foe_on_path),
    );
    let rest = |s: &Survey| {
        format!(
            "{} {} {} {:?} {} {:?}",
            s.scan, s.scan_done, s.nearest, s.nearest_point, s.escape, s.escape_point
        )
    };
    field("scan, plus proche, évasion", rest(ours), rest(game));
    field(
        "bullet_steps",
        format!("{:?}", ours.bullet_steps),
        format!("{:?}", game.bullet_steps),
    );
    for m in 0..3 {
        field(
            &format!("scores[{m}]"),
            format!("{:?}", ours.scores[m]),
            format!("{:?}", game.scores[m]),
        );
    }
    out
}

/// La prédiction de l'attaque chargée du cerveau de l'adversaire relevée (`+0x614` à `+0x63C`).
fn game_forecast(ai: &[&str]) -> ChargeForecast {
    let word = |off: usize| hex(ai[7 + off / 4]) as i32;
    let vec = |off: usize| Vec3::from_raw([word(off), word(off + 4), word(off + 8)]);
    ChargeForecast {
        would_hit: word(0x614) != 0,
        hit_steps: word(0x618),
        windup_steps: word(0x61C),
        rush_steps: word(0x620),
        sweep_start: vec(0x624),
        sweep_move: vec(0x630),
        radius: Fx32::from_raw(word(0x63C)),
    }
}

/// Les menaces relevées dans le cerveau de l'adversaire (`+0x5F8` à `+0x610`), et les balles
/// vers lui (`+0x5F0`).
fn game_threats(ai: &[&str]) -> (Threats, i32) {
    let word = |off: usize| hex(ai[7 + off / 4]) as i32;
    // Les délais rendus ne sont pas comparés (une décision peut les reposer).
    let threats = Threats {
        bomb_cooldown: 0,
        bomb: word(0x5FC) != 0,
        bomb_min: word(0x600),
        pod_cooldown: 0,
        pod: word(0x60C) != 0,
        pod_min: word(0x610),
    };
    (threats, word(0x5F0))
}
