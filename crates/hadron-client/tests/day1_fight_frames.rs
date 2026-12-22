//! 12.4, jour 1, partie d5 (EXP-073) : les combats du jour 1 dessinés contre les empreintes du
//! jeu.
//!
//! Relevé : les fenêtres de `story_fights.sh` (`traces/story/day1/fights/w<s>/out/`) : le
//! carnet du combat (`garage.log` : `K`, `J` les tours et la manette, `Z` et `Y` les fins
//! d'image et les échanges de tampons) et l'empreinte de chaque image (`frames.log`,
//! `HadronFrames`).
//!
//! Image : la cassette du combat rejouée dans la séance de combat du client (sans la carte),
//! et chaque image du jeu comparée à l'empreinte de ce que nous montrions à ce moment-là.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::Adventure;
use hadron_client::free_battle_scene::FreeBattleSession;
use hadron_sim::Buttons;
use hadron_sim::garage::Touch;

use crate::files::{repo_root, shared_rom, trace};
use crate::fingerprint::{Screens, captured_fingerprints, fingerprint, game_fingerprints};
use crate::free_battle_frames::{Scene, events, film_keys, rand_back};

/// Un dessin de la séance, montré à partir de l'image `from` (jusqu'au dessin suivant).
struct Shown {
    from: i64,
    images: Screens,
    /// Un tour de chargement ou irrégulier de la console (non imité).
    irregular: bool,
}

/// Les images du jeu comparées (identiques, écarts : image du jeu) et les tours de combat dont
/// la logique a été comparée.
pub(crate) struct Tally {
    pub(crate) same: usize,
    pub(crate) differ: Vec<i64>,
    pub(crate) logic: usize,
    /// Les images différentes d'un tour de chargement ou irrégulier de la console.
    pub(crate) irregular: usize,
}

/// Les vraies captures de quelques images des combats du jour 1 (`story_shots.sh`, ou la même
/// commande avec l'aide du relevé) ; seules comptent celles du film jugé (même empreinte).
const SHOTS: [&str; 6] = [
    "traces/story/day1/fights/shots",
    "traces/story/day1/dream/shots",
    "traces/story/day1/dream/shots_b",
    "traces/story/day1/dream/shots_c",
    "traces/story/day1/timeup/shots",
    "traces/story/day1/timeup/shots_b",
];

/// Les pixels différents de deux écrans RGBA et leur cadre (x0, y0, x1, y1).
fn differing(ours: &[u8], theirs: &[u8]) -> (usize, Option<(usize, usize, usize, usize)>) {
    let mut count = 0;
    let mut frame: Option<(usize, usize, usize, usize)> = None;
    for (i, (a, b)) in ours.chunks(4).zip(theirs.chunks(4)).enumerate() {
        if a[..3] != b[..3] {
            count += 1;
            let (x, y) = (i % 256, i / 256);
            frame = Some(frame.map_or((x, y, x, y), |f| {
                (f.0.min(x), f.1.min(y), f.2.max(x), f.3.max(y))
            }));
        }
    }
    (count, frame)
}

/// Les écarts regroupés en plages d'images consécutives (première, dernière).
pub(crate) fn runs(differ: &[i64]) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for &n in differ {
        match out.last_mut() {
            Some(r) if r.1 + 1 == n => r.1 = n,
            _ => out.push((n, n)),
        }
    }
    out
}

/// L'aide du relevé (`npc_one_hp.lua`, `HADRON_ONE_HP`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Help {
    /// Aucune (`none`).
    None,
    /// L'adversaire à 1 PV (`foe`).
    FoeOneHp,
    /// Nos PV remis à leur valeur de départ à chaque fin d'image (`keep`).
    KeepOurs,
    /// Nos PV à 1 (`ours` : une défaite).
    OursOneHp,
    /// Une mission à combo (`HADRON_COMBO_GOAL`, 12.5) : l'adversaire garde ses PV tant que le
    /// plus gros combo qu'il a subi est sous ce seuil, puis il est mis à 1 PV.
    FoeOneHpAfterCombo(i32),
}

/// Les combats dont le premier tour a duré deux images au lieu d'une (relevé, image de ce
/// tour) : le chargement finit à un instant de l'image que le carnet ne note pas `[INCONNU]`
/// (surv_win : les combats 2 et 3 ont les mêmes lignes de départ, le gris de la jauge du
/// combat 3 est un cran devant sur tout le combat). Défaut de la console, non imité par le client.
const LATE_STARTS: [(&str, i64); 1] = [("traces/teleport/surv_win/fight/", 3531)];

/// Les scènes de fin dont le premier tour après le chargement a duré deux images au lieu d'une
/// (relevé, image du tour qui suit) : son départ tombe une image avant sa fin d'image (ligne `Z`),
/// ce que le carnet ne note pas ; le tour suivant compte donc 2 images, et non 1
/// `[CRA][CONFIRMÉ M6-c0 : pulse_probe.lua et HADRON_PEEK, FramesSinceLastTick 11 puis 2 dans
/// surv_lost, la troisième fin de surv_win et boss_gun, 11 puis 1 dans hadron18 et les deux
/// autres fins de surv_win]`. La jauge et le fondu du grand mot comptent ces images. Défaut de la console,
/// non imité par le client.
const SLOW_ENDING_STARTS: [(&str, i64); 3] = [
    ("traces/teleport/boss_gun/fight/", 3234),
    ("traces/teleport/surv_lost/fight/", 1963),
    ("traces/teleport/surv_win/fight/", 5065),
];

/// Un combat du jour 1 : sa fenêtre de relevé, l'adversaire et les règles (le `BattleStart` du
/// script), l'aide du relevé.
pub(crate) struct StoryFight {
    pub(crate) dir: &'static str,
    pub(crate) commander: &'static str,
    pub(crate) rules: &'static str,
    pub(crate) help: Help,
    /// Une mission (12.5) : son groupe et son rang (depuis 0) dans la table des sujets ;
    /// l'adversaire et les règles sont alors ceux de sa ligne.
    pub(crate) mission: Option<(i32, i32)>,
}

/// La sauvegarde au départ de la séance : le bloc système de la fenêtre et la dernière photo du
/// bloc de partie d'avant l'image `before` (sinon le bloc de la fenêtre).
fn save_before(dir: &str, before: i64) -> Option<hadron_formats::Save> {
    let read = |name: &str| std::fs::read(repo_root().join(format!("{dir}{name}"))).ok();
    let mut game = read("save_game.bin")?;
    if let Some(blocks) = trace(format!("{dir}blocks.log")) {
        for line in blocks.lines() {
            let f: Vec<&str> = line.split(';').collect();
            if f.len() == 4 && f[0] == "D" && f[2] == "game" && f[1].parse::<i64>().ok()? < before {
                game = (0..f[3].len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&f[3][i..i + 2], 16).expect("hexa"))
                    .collect();
            }
        }
    }
    Some(hadron_formats::Save {
        system: Some(hadron_formats::SystemBlock::from_bytes(&read("save_system.bin")?).ok()?),
        game: Some(hadron_formats::GameBlock::from_bytes(&game).ok()?),
        records: None,
        broken: false,
    })
}

/// Ce que le juge pilote : la séance seule, ou la boucle du client (`--game`, partie e) qui la
/// monte et la joue.
enum Driver<'a> {
    Alone(Box<FreeBattleSession>),
    Loop(&'a mut Adventure),
}

impl Driver<'_> {
    /// La séance en cours (dans la boucle : absente avant son premier tour et après sa sortie).
    fn get(&mut self) -> Option<&mut FreeBattleSession> {
        match self {
            Driver::Alone(s) => Some(s),
            Driver::Loop(f) => f.free_battle.as_deref_mut(),
        }
    }

    /// Un tour (touches tenues, stylet, images) ; vrai quand la séance rend la main.
    fn tour(&mut self, keys: Buttons, touch: Touch, frames: u16) -> bool {
        match self {
            Driver::Alone(s) => s.tour(keys, touch, frames),
            Driver::Loop(f) => {
                f.touch_was_down = touch.was_down;
                f.touching = touch.down;
                f.touch_at = (touch.x, touch.y);
                f.tour(keys.bits(), frames);
                crate::sound_judge::hear(&f.sounds);
                // (La séance sortie : la carte reprend, ou l'arcade passe au combat suivant.)
                f.free_battle.is_none()
            }
        }
    }

    fn images(&self, first: bool) -> Screens {
        match self {
            Driver::Alone(s) => s.images(first),
            Driver::Loop(f) => match &f.free_battle {
                Some(s) => s.images(first),
                None => f.battle_shown[usize::from(!first)].clone(),
            },
        }
    }

    fn exit_images(&self, first: bool) -> Option<Screens> {
        match self {
            Driver::Alone(s) => s.exit_images(first),
            Driver::Loop(f) => match &f.free_battle {
                Some(s) => s.exit_images(first),
                None => f.battle_exit[usize::from(!first)].clone(),
            },
        }
    }
}

/// Le réglage du juge sur une séance neuve : la scène de fin suit les tours du relevé (le
/// rattrapage après le chargement, la dérive de l'horloge de la console : non imités par le
/// client) ; les graines posées au retour du combat (`RandSeed(ReadTickCounter())`, appelée
/// depuis `0x02016E28` : le compteur de la console, relevé par `rand_calls.lua`, non imitable ;
/// le rêve, sans scène de fin, n'en a pas) ; l'aide à 1 PV du relevé.
fn setup(session: &mut FreeBattleSession, commander: &str, help: Help) {
    session.follow_ending_tours();
    let seeds = repo_root().join(format!(
        "traces/story/day1/fights/rand_{commander}/rand_calls.log"
    ));
    if let Ok(text) = std::fs::read_to_string(seeds) {
        session.reseeds.extend(text.lines().filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "S" && f[2] == "02016E28")
                .then(|| u32::from_str_radix(f[3], 16).expect("graine"))
        }));
    }
    session.set_one_hp(hadron_sim::training::OneHp {
        ours: help == Help::OursOneHp,
        foe: help == Help::FoeOneHp,
    });
}

/// Les empreintes de toutes les captures de `dir`, lues une seule fois par dossier : un relevé à
/// plusieurs séances (l'arcade) est rejoué séance par séance.
fn all_captures(dir: &str) -> Vec<u64> {
    static CACHE: std::sync::Mutex<Vec<(String, Vec<u64>)>> = std::sync::Mutex::new(Vec::new());
    let mut cache = CACHE.lock().expect("cache des captures");
    if let Some((_, prints)) = cache.iter().find(|(d, _)| d == dir) {
        return prints.clone();
    }
    // Un relevé léger (`HADRON_ARCADE_SHOTS`) n'a que les captures des écrans de l'arcade : celles
    // de toutes les images du même film sont dans le dossier voisin `releve/`.
    let shots = if repo_root().join(format!("{dir}00001.png")).exists() {
        dir.to_owned()
    } else {
        format!("{dir}../releve/")
    };
    let prints = captured_fingerprints(&shots, 1);
    cache.push((dir.to_owned(), prints.clone()));
    prints
}

/// Rejoue la séance de combat de la fenêtre de `f` (page *Enemy*, écran d'avant-combat, combat,
/// scène de fin ; le rêve : le combat seul) ; `None` sans ROM ni relevé. `shift` : nos images
/// comparées à celles du jeu décalées d'autant (0 ; le témoin, 1).
/// Les changements du stylet dans les touches du pilote du relevé (`<dir>../play/play.keys`,
/// une ligne `image;touches` à chaque changement ; `Touch@x@y` : le stylet posé) ; rien sans
/// ce fichier.
fn pen_changes(dir: &str) -> Vec<(i64, Option<(i32, i32)>)> {
    let keys = trace(format!("{dir}../play/play.keys")).unwrap_or_default();
    keys.lines()
        .filter_map(|l| {
            let (image, held) = l.split_once(';')?;
            let at = held.split(',').find_map(|k| {
                let mut f = k.strip_prefix("Touch@")?.split('@');
                Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
            });
            Some((image.parse().ok()?, at))
        })
        .collect()
}

pub(crate) fn replay(f: &StoryFight, shift: i64, flow: Option<&mut Adventure>) -> Option<Tally> {
    replay_from(f, shift, flow, 0)
}

/// Comme [`replay`], pour un relevé à plusieurs séances de combat à la suite (l'arcade, 12.5) :
/// la séance dont le premier tour tombe à l'image `from` ou après.
pub(crate) fn replay_from(
    f: &StoryFight,
    shift: i64,
    flow: Option<&mut Adventure>,
    from: i64,
) -> Option<Tally> {
    let (dir, help) = (f.dir, f.help);
    let rom = shared_rom()?;
    // Une mission : l'adversaire et les règles de sa ligne dans la table des sujets.
    let mission = f
        .mission
        .map(|(group, rank)| hadron_assets::mission(&rom, group, rank).expect("mission"));
    let (commander, rules_name) = match &mission {
        Some(m) => (m.commander.as_str(), m.rules.as_str()),
        None => (f.commander, f.rules),
    };
    let Some(garage) = trace(format!("{dir}garage.log")) else {
        eprintln!("{dir} : relevé absent, test ignoré.");
        return None;
    };
    let text = |name: &str| trace(format!("{dir}{name}")).unwrap_or_default();
    let (all, _) = events(
        &text("map_film.log"),
        &garage,
        &text("npc_film.log"),
        &text("screens.log"),
    );
    let keys = film_keys(&text("screens.log"));
    // La séance : du premier tour qui n'est pas de la carte jusqu'à son retour sur la carte.
    let first_tour = all
        .iter()
        .position(|e| e.scene != Scene::Map && e.image >= from)
        .expect("séance");
    let events = &all[first_tour..];
    // Les images du jeu : leurs empreintes relevées (`HadronFrames`), sinon celles des captures
    // du dossier, depuis le premier tour de la séance.
    let game = repo_root()
        .join(format!("{dir}frames.log"))
        .exists()
        .then(|| game_fingerprints(&format!("{dir}frames.log")))
        .flatten()
        .unwrap_or_else(|| {
            if from > 0 {
                all_captures(dir)
            } else {
                captured_fingerprints(dir, events[0].image)
            }
        });
    let rules = hadron_assets::load_battle_rules(&rom, rules_name).expect("règles");
    let start_hp = rules.start_hp;
    let save = save_before(dir, events[0].image).map(std::sync::Arc::new);
    let loadout = save
        .as_deref()
        .map(|s| {
            hadron_assets::read_saved_game(&rom, s)
                .expect("partie")
                .loadout
        })
        .unwrap_or_default();
    // Une mission : la graine posée au retour du combat et son image, relevées par
    // `teleport_seed.sh` (lignes `S;image;graine;appelant`).
    // (L'arcade : les mêmes graines, celles de cette séance et des suivantes ; l'après-jeu, AJ3 :
    // celle d'un combat d'histoire téléporté.)
    let mission_seeds: Vec<(i64, u32)> =
        std::fs::read_to_string(repo_root().join(format!("{dir}../seed/rand_seed.log")))
            .ok()
            .map(|text| {
                text.lines()
                    .filter_map(|l| {
                        let f: Vec<&str> = l.split(';').collect();
                        (f[0] == "S" && f[3] == "02016E28").then(|| {
                            (
                                f[1].parse().expect("image"),
                                u32::from_str_radix(f[2], 16).expect("graine"),
                            )
                        })
                    })
                    .filter(|&(image, _)| image >= from)
                    .collect()
            })
            .unwrap_or_default();
    let mut driver = match flow {
        Some(flow) => {
            // La boucle monte la séance elle-même (le `BattleStart` du script, le générateur de la
            // carte) ; le réglage du juge y est posé dès sa création.
            // (Une mission : la boucle l'a déjà réglée ; ses graines relevées d'abord.)
            let (commander, help) = (commander.to_owned(), help);
            let seeds: Vec<u32> = mission_seeds.iter().map(|s| s.1).collect();
            flow.free_battle_setup = Some(Box::new(move |s| {
                s.reseeds.extend(seeds.iter().copied());
                setup(s, &commander, help)
            }));
            Driver::Loop(flow)
        }
        None => {
            let mut session = FreeBattleSession::new(
                rom.clone(),
                commander,
                rules,
                loadout,
                save,
                hadron_sim::Rand::from_seed(0),
            )
            .expect("séance de combat");
            if let Some(m) = &mission {
                session.set_mission(m);
            }
            // Les graines du retour relevées par `teleport_seed.sh` (missions, M6-b).
            session.reseeds.extend(mission_seeds.iter().map(|s| s.1));
            setup(&mut session, commander, help);
            Driver::Alone(Box::new(session))
        }
    };
    // La graine : celle qui, après le départ du combat et son premier pas, donne le générateur
    // relevé au premier tour (comme `judge_fights`) ; posée au premier tour de combat de la
    // séance (le premier `K` à partir de son départ : un relevé à plusieurs séances, M6-b).
    let first_rand = garage
        .lines()
        .filter_map(|l| l.strip_prefix("K;"))
        .find(|l| {
            l.split(';')
                .next()
                .and_then(|v| v.parse::<i64>().ok())
                .is_some_and(|image| image >= events[0].image)
        })
        .and_then(|l| l.split(';').nth(3))
        .map(|v| u32::from_str_radix(v, 16).expect("générateur"))
        .expect("premier tour");
    // Les Robos relevés au départ de chaque tour de combat (lignes `Q` qui suivent chaque `K`)
    // et la phase de l'arbitre : la logique de la séance comparée, comme `judge_fights`.
    let mut robos: Vec<(i32, Vec<Vec<&str>>)> = Vec::new();
    for line in garage.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "K" => robos.push((f[3].parse().expect("phase"), Vec::new())),
            "Q" => {
                if let Some((_, r)) = robos.last_mut() {
                    r.push(f[2..].to_vec());
                }
            }
            _ => {}
        }
    }

    let dump: Vec<i64> = std::env::var("HADRON_DUMP")
        .map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect())
        .unwrap_or_default();
    // `HADRON_POLYS=<carnet>;<départ>` : les listes relevées par `npc_launch_draw.lua` (image du
    // film = départ + étiquette), comparées à nos listes des tours voisins.
    let polys_log = std::env::var("HADRON_POLYS").ok();
    let mut our_lists: Vec<(i64, hadron_client::software::DrawList)> = Vec::new();
    let mut shown: Vec<Shown> = Vec::new();
    let mut tally = Tally {
        same: 0,
        differ: Vec::new(),
        logic: 0,
        irregular: 0,
    };
    // La reprise du jeu après le chargement de la scène de fin : sa première fin d'image après
    // le blanc. La durée du chargement varie d'une arène à l'autre (retard de la console, non
    // imité) : le premier pas de notre scène de fin y est calé, depuis le tour du verdict.
    let resume = events
        .windows(2)
        .find(|w| w[0].scene == Scene::Fight && w[1].scene == Scene::Ending)
        .map(|w| w[1].image - 1);
    let calage: i64 = std::env::var("HADRON_CALAGE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    // L'arcade : l'image où le panneau de score de cette séance est créé (`arcade.log`, ligne
    // `U;image;adresse;fin`) : son départ suit l'horloge de la console depuis ce moment.
    let panel_created: Option<i64> = (from > 0).then(|| text("arcade.log")).and_then(|log| {
        log.lines().find_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f.len() == 4 && f[0] == "U" && f[3] == "fin")
                .then(|| f[1].parse::<i64>().expect("image"))
                .filter(|&image| image >= from)
        })
    });
    let mut verdict_at: Option<i64> = None;
    let mut align = |session: Option<&mut FreeBattleSession>, image: i64| {
        if verdict_at.is_none()
            && let Some(session) = session
            && session.finale().is_some()
            && let Some(resume) = resume
        {
            verdict_at = Some(image);
            if let Some(created) = panel_created {
                session.set_ending_arcade_panel_created((created - image).max(0) as u32);
            }
            // Le compte de la scène part de la fin du tour du verdict (sa seconde image).
            session.set_ending_first_step((resume - image - 1 + calage) as u32);
            if std::env::var("HADRON_END").is_ok() {
                eprintln!(
                    "VERDICT image {image}, reprise {resume}, premier pas {}",
                    resume - image + calage
                );
            }
        }
    };
    // Les tours de combat déjà joués (le rang de leur ligne `K`) : ceux des séances d'avant.
    let mut fights = all[..first_tour]
        .iter()
        .filter(|e| e.scene == Scene::Fight)
        .count();
    let first_fight = fights;
    let mut touching = false;
    // Le stylet des tours de combat (M6-b) : le carnet ne le note pas ; les touches du pilote
    // le donnent (`play/play.keys`), à l'image `K` de chaque tour, comme le juge de la logique.
    let pen = pen_changes(dir);
    let pen_at = |image: i64| {
        pen.iter()
            .rev()
            .find(|(i, _)| *i <= image)
            .and_then(|(_, at)| *at)
    };
    // La séance a rendu la main (la carte reprend) : sa dernière image, puis plus rien.
    let mut left = false;
    let mut frame = events[0].image;
    for (k, e) in events.iter().enumerate() {
        if left || e.scene == Scene::Map {
            break;
        }
        let prev = k.checked_sub(1).map(|p| &events[p]);
        let put = |shown: &mut Vec<Shown>, from: i64, images: Screens, irregular: bool| {
            let at = shown.partition_point(|s| s.from <= from);
            shown.insert(
                at,
                Shown {
                    from,
                    images,
                    irregular,
                },
            );
        };
        // Le jeu charge la scène de fin pendant son blanc tenu (aucun tour au carnet) ; la
        // séance, qui ne fige pas, tient ce blanc en tours (comme `free_battle_frames`).
        if e.scene == Scene::Ending
            && let Some(p) = prev.filter(|p| p.scene == Scene::Fight)
        {
            let z = p.two_d.unwrap_or(p.image + 2);
            // Toutes les images de l'écart, même impair (un dernier tour d'une image) : la
            // scène de fin compte ses pas en images depuis le verdict.
            // Les touches tenues du film à chaque tour du blanc : la scène n'en garde que la
            // lecture du jeu à verdict + 28 (`hadron_sim::ending::BLANK_PAD_READ`).
            let held_at = |image: i64| {
                keys.iter()
                    .rev()
                    .find(|(at, _)| *at <= image)
                    .map_or(0, |&(_, k)| k)
            };
            // La lecture de la manette du blanc suit de trois images la graine du retour ; notre
            // scène la fait au tour de verdict + 28. Quand la graine relevée tombe ailleurs
            // (selon la durée du chargement : verdict + 24 ou + 25 dans les missions), les
            // touches du film sont décalées d'autant `[CRA][vérifié EXP-073 :
            // mis_time_up, A à graine + 3 : le saut ; mis_ready, A à graine + 4 : pas de saut]`.
            let pad_shift = mission_seeds
                .first()
                .map_or(0, |&(seed_at, _)| p.image + 28 - (seed_at + 3));
            let (mut at, mut i) = (p.image + i64::from(p.frames), 0);
            while at < e.image {
                let frames = (e.image - at).min(2);
                let held = Buttons::from_bits(held_at(at - pad_shift));
                // (*Quit* du menu de pause : la séance rend la main ici, sans scène de fin.)
                if !left {
                    left = driver.tour(held, Touch::default(), frames as u16);
                }
                align(driver.get(), at);
                if std::env::var("HADRON_END").is_ok()
                    && (at > e.image - 6 || (p.image + 20..p.image + 34).contains(&at))
                {
                    let f = driver.get().and_then(|s| s.finale());
                    eprintln!(
                        "BLANC image {at} ({frames}) touches {:#x} : pas {:?}, image {:?}, luminosité {:04X?}",
                        held.bits(),
                        f.map(|f| f.steps),
                        f.map(|f| f.frame),
                        f.map(|f| f.master_bright())
                    );
                }
                put(&mut shown, z + 4 + 2 * i, driver.images(true), false);
                if frames == 2 {
                    put(&mut shown, z + 5 + 2 * i, driver.images(false), false);
                }
                at += frames;
                i += 1;
            }
        }
        if e.scene == Scene::Fight {
            // La séance seule : la graine qui redonne le générateur relevé au premier tour ; dans
            // la boucle, elle doit venir de la carte (jugé par la logique des tours).
            if fights == first_fight
                && let Driver::Alone(session) = &mut driver
            {
                let seed = (0..4000)
                    .scan(first_rand, |s, _| {
                        *s = rand_back(*s);
                        Some(*s)
                    })
                    .find(|&seed| session.rand_after_first_step(seed) == first_rand)
                    .expect("graine introuvable");
                if std::env::var("HADRON_SEED").is_ok() {
                    eprintln!("GRAINE du combat (séance seule) : {seed:08X}");
                }
                session.restart(seed);
            }
            if let Some((phase, words)) = robos.get(fights).filter(|(p, _)| *p >= 5)
                && let Some(session) = driver.get()
            {
                let t = &session.training;
                let foe = t.foe.as_ref().expect("adversaire");
                let seen = |m: &hadron_sim::walk::Mover, state: i32, hp: i32| {
                    (m.walker.position.raw(), m.walker.velocity.raw(), state, hp)
                };
                let ours = [
                    seen(&t.mover, t.animator.state, t.health.hp),
                    seen(&foe.mover, foe.animator.state, foe.health.hp),
                ];
                let game: Vec<_> = words
                    .iter()
                    .map(|w| {
                        let b = crate::assets_common::Bytes::robo(w);
                        (
                            b.vec(0x70).raw(),
                            b.vec(0x7C).raw(),
                            b.i32(0x48),
                            b.i32(0x34),
                        )
                    })
                    .collect();
                assert_eq!(
                    ours[..],
                    game[..],
                    "tour {k} (image {}, phase {phase}) : la logique s'écarte du jeu",
                    e.image
                );
                tally.logic += 1;
            }
            fights += 1;
        }
        if let Some(p) = e.touch {
            touching = p[6] == 1;
        }
        let was = prev.and_then(|p| p.touch).is_some_and(|p| p[6] == 1);
        let touch = match (e.scene, prev) {
            (Scene::Fight, Some(p)) if p.scene == Scene::Fight => {
                let at = pen_at(e.image);
                Touch {
                    was_down: pen_at(p.image).is_some(),
                    down: at.is_some(),
                    x: at.map_or(0, |a| a.0),
                    y: at.map_or(0, |a| a.1),
                }
            }
            _ => Touch {
                was_down: was,
                down: touching,
                x: e.touch.map_or(0, |p| p[4] as i32),
                y: e.touch.map_or(0, |p| p[5] as i32),
            },
        };
        // Les touches : lues tout de suite (écran d'avant-combat, scène de fin), sinon au départ
        // du tour suivant (données à la fin de celui-ci).
        let feed = match e.scene {
            Scene::Ready | Scene::Ending => e.reads,
            _ => match events.get(k + 1) {
                Some(n) if !matches!(n.scene, Scene::Ready | Scene::Ending) => n.reads,
                _ => 0,
            },
        };
        if polys_log.is_some()
            && let Some(session) = driver.get()
        {
            for painter in session.garage_painters_mut() {
                painter.keep_list = true;
                painter.last_list = None;
            }
        }
        // La 3D du tour d'avant : visible deux images après l'effet de son échange de tampons
        // (ligne `Y`), au lieu de l'image qui suit sa fin (un tour d'une image : plus tard).
        if e.scene == Scene::Ending
            && let Some(swap) = e.three_d
            && let Some(session) = driver.get()
        {
            session.delay_ending_swap((swap + 2 - e.image).max(0) as u32);
        }
        // Autour d'un tour d'une image de la dérive, le fondu du grand mot compte les images
        // d'un départ de tour au suivant : 2 pour ce tour, 1 pour le suivant.
        let drift = |k: usize| {
            k > 0
                && events[k].scene == Scene::Ending
                && events[k].frames == 1
                && events[k - 1].scene == Scene::Ending
                && events[k - 1].frames == 2
        };
        if let Some(session) = driver.get() {
            let slow_start =
                e.scene == Scene::Ending && SLOW_ENDING_STARTS.contains(&(dir, e.image));
            if slow_start || drift(k) {
                session.set_ending_tour_elapsed(2);
            } else if k > 0 && drift(k - 1) {
                session.set_ending_tour_elapsed(1);
            }
        }
        // Les images que compte un tour de combat (`FrameTickUpdate` : l'écart avec le départ du
        // tour d'avant, borné de 1 à 11) `[CRA][code lu ; CONFIRMÉ EXP-073 : le gris de la jauge
        // de survie après le gel du chargement des dés, 11 images comptées pour 13 écoulées]`.
        // Le départ d'un tour : la fin d'image du tour d'avant (sa ligne `Z`), et non sa propre
        // ligne `K`, que le guet note parfois une image plus tard (surv_lost : `K` à 853, 856,
        // 857 pour des fins d'image à 855, 857, 859).
        let ends = |n: usize| {
            let p = k.checked_sub(n).map(|p| &events[p])?;
            p.two_d.filter(|_| p.scene == Scene::Fight)
        };
        let counted = match (e.scene, ends(1), ends(2)) {
            (Scene::Fight, Some(now), Some(before)) => (now - before).clamp(1, 11) as u16,
            // Le deuxième tour du combat : le premier, qui suit le chargement, n'a duré qu'une
            // image (deux pour les combats de `LATE_STARTS`).
            (Scene::Fight, Some(_), None) => {
                1 + u16::from(prev.is_some_and(|p| LATE_STARTS.contains(&(dir, p.image))))
            }
            _ => e.frames,
        };
        if !left {
            left = driver.tour(Buttons::from_bits(feed), touch, counted);
        }
        align(driver.get(), e.image);
        if std::env::var("HADRON_END").is_ok() && e.scene == Scene::Ending {
            let f = driver.get().and_then(|s| s.finale());
            eprintln!(
                "FIN image {} ({}) : pas {:?}, image {:?}, touches {feed:#x}, sortie {left}, BLDALPHA {:04X?}, mot {:?}, luminosité {:04X?}",
                e.image,
                e.frames,
                f.map(|f| f.steps),
                f.map(|f| f.frame),
                f.map(|f| f.bldalpha()),
                f.and_then(|f| f.word).map(|w| w.counter),
                f.map(|f| f.master_bright())
            );
            if let Some(a) = f.and_then(|f| f.arcade) {
                eprintln!("    arcade : {a:?}");
            }
            if let Some(r) = f.and_then(|f| f.retry) {
                eprintln!(
                    "    TRY AGAIN? : tours {}, oui {}, validé {}",
                    r.tours, r.yes, r.decided
                );
            }
            if let Some(p) = f.and_then(|f| f.panel) {
                eprintln!(
                    "    panneau : tours {}, lignes {}, mention {:?}, gains {:?}",
                    p.tours,
                    p.rows(),
                    p.mention_scale(),
                    p.shown_gain()
                );
            }
        }
        if polys_log.is_some()
            && let Some(session) = driver.get()
            && let Some(list) = session
                .garage_painters_mut()
                .find_map(|p| p.last_list.take())
        {
            our_lists.push((e.image, list));
        }
        // L'aide qui garde nos PV, écrite à chaque fin d'image : après chaque tour.
        if help == Help::KeepOurs
            && let Some(session) = driver.get()
            && session.training.health.hp < start_hp[0]
        {
            session.training.health.hp = start_hp[0];
        }
        // Le combo demandé fait : l'aide écrit 1 dans les PV de l'adversaire.
        if let Help::FoeOneHpAfterCombo(goal) = help
            && let Some(foe) = driver.get().and_then(|s| s.training.foe.as_mut())
            && foe.health.combo.best >= goal
            && foe.health.hp > 1
        {
            foe.health.hp = 1;
        }
        if polys_log.is_some()
            && e.scene == Scene::Fight
            && let Some(list) = driver.get().and_then(|s| s.last_list.clone())
        {
            our_lists.push((e.image, list));
        }
        if polys_log.is_some()
            && e.scene == Scene::Ending
            && let Some(scene) = driver.get().and_then(|s| s.end_scene_mut())
        {
            scene.keep_list = true;
            if let Some(list) = scene.last_list.take() {
                our_lists.push((e.image, list));
            }
        }
        // Ce que le tour montre, et à partir de quelle image (les règles de
        // `free_battle_frames`).
        let next_tour = match events.get(k + 1) {
            Some(n) if n.scene == e.scene => n.image,
            _ => e.image + 2,
        };
        // Un tour de chargement d'une séance du Garage (ses trois premiers), un tour de l'écran
        // d'avant-combat irrégulier : les copies au VBlank tombent à d'autres images (non imité).
        let loading = |k: usize| {
            k < 3
                || events[k.saturating_sub(3)..k]
                    .iter()
                    .any(|p| p.scene != events[k].scene)
        };
        let irregular = match e.scene {
            Scene::Garage(_) => loading(k),
            Scene::Ready => {
                e.frames != 2
                    || events
                        .get(k + 1)
                        .is_some_and(|n| n.scene == e.scene && n.frames != 2)
            }
            _ => false,
        };
        let mut dates: Vec<(i64, Screens, bool)> = Vec::new();
        match e.scene {
            Scene::Map => {}
            Scene::Ready => {
                dates.push((next_tour, driver.images(true), irregular));
                dates.push((next_tour + 1, driver.images(false), irregular));
            }
            Scene::Garage(_) => {
                let two_d = e.two_d.unwrap_or(next_tour);
                if let Some(d) = e.three_d.filter(|&d| d < two_d) {
                    let first_irregular = irregular || (k > 0 && loading(k - 1));
                    dates.push((d + 2, driver.images(true), first_irregular));
                }
                dates.push((two_d + 2, driver.images(false), irregular));
            }
            // La scène de fin avance image par image ; le premier tour après le chargement se
            // voit deux images plus tôt, et le blanc tenu s'arrête là.
            Scene::Ending => {
                let first = prev.is_none_or(|p| p.scene != Scene::Ending);
                // Un tour d'une image au milieu de la scène (dérive de l'horloge de la console,
                // pas le rattrapage du début) tourne dans sa propre image : ses effets ne se
                // voient qu'à la suivante, l'image d'avant reste à l'écran (captures de cmd002,
                // 35 254).
                let late = drift(k);
                let at = e.image + i64::from(late);
                if first {
                    shown.retain(|s| s.from < at);
                }
                // L'image même d'un tel tour : nous y gardons l'image d'avant ; quand la caméra
                // bouge encore (une défaite par KO non sautée), le jeu y montre autre chose
                // (un retard de la console, non imité : captures de mis_time_no, 2 985, 3 042,
                // 3 047).
                if late && let Some(last) = shown.last() {
                    let images = last.images.clone();
                    put(&mut shown, e.image, images, true);
                }
                dates.push((at, driver.images(true), false));
                dates.push((at + 1, driver.images(false), false));
            }
            // Le combat : le dessin du tour d'avant (un tour de retard) ; le tour de sortie du
            // rêve montre en plus sa propre image (la fin du fondu) à ses propres dates.
            Scene::Fight => {
                if let Some(p) = prev.filter(|p| p.scene == Scene::Fight) {
                    if let Some(d) = p.three_d {
                        dates.push((d + 2, driver.images(true), false));
                    }
                    if let Some(d) = p.two_d {
                        dates.push((d + 2, driver.images(false), false));
                    }
                }
                // Le tour de sortie (le rêve, ou le verdict avant la scène de fin) montre aussi
                // sa propre image, la fin du fondu, à ses propres dates.
                let to_ending = events.get(k + 1).is_some_and(|n| n.scene == Scene::Ending);
                if left || to_ending {
                    for (d, first) in [(e.three_d, true), (e.two_d, false)] {
                        if let (Some(d), Some(images)) = (d, driver.exit_images(first)) {
                            dates.push((d + 2, images, false));
                        }
                    }
                }
            }
        }
        for (from, images, irregular) in dates {
            put(&mut shown, from, images, irregular);
        }
        let mut next_image = events.get(k + 1).map_or(e.image + 2, |n| n.image);
        // Une séance d'arcade sortie : la suite (le classement, la carte) n'est plus à elle.
        if from > 0 && left {
            next_image = next_image.min(e.image + 2);
        }
        while frame < next_image {
            let n = frame;
            frame += 1;
            let Some(at) = shown.iter().rposition(|s| s.from <= n) else {
                continue;
            };
            shown.drain(..at);
            let Some(&theirs) = game.get((n + shift) as usize).filter(|&&f| f != 0) else {
                continue;
            };
            let (top, bottom) = &shown[0].images;
            if dump.contains(&n) {
                let out = repo_root().join("target/tmp/day1_fights");
                std::fs::create_dir_all(&out).expect("dossier");
                image::save_buffer(
                    out.join(format!("{n:05}.png")),
                    &[top.as_slice(), bottom].concat(),
                    256,
                    384,
                    image::ColorType::Rgba8,
                )
                .expect("écriture");
            }
            // Une vraie capture de cette image (`story_shots.sh`) : les pixels faux de chaque
            // écran et leur cadre (x0, y0, x1, y1).
            for shot in SHOTS
                .iter()
                .filter_map(|d| image::open(repo_root().join(format!("{d}/{n:05}.png"))).ok())
            {
                let shot = shot.to_rgba8().into_raw();
                let (st, sb) = shot.split_at(256 * 192 * 4);
                if fingerprint(st, sb) == theirs {
                    eprintln!(
                        "image {n} : haut {:?}, bas {:?}",
                        differing(top, st),
                        differing(bottom, sb)
                    );
                }
            }
            if fingerprint(top, bottom) == theirs {
                tally.same += 1;
            } else if shown[0].irregular {
                tally.irregular += 1;
            } else {
                tally.differ.push(n);
                // Diagnostic (`HADRON_DIFF`) : les pixels faux de chaque écran et leur cadre,
                // d'après la capture du relevé.
                if std::env::var("HADRON_DIFF").is_ok()
                    && let Ok(shot) = image::open(repo_root().join(format!("{dir}{n:05}.png")))
                {
                    let shot = shot.to_rgba8().into_raw();
                    let (st, sb) = shot.split_at(256 * 192 * 4);
                    eprintln!(
                        "image {n} : haut {:?}, bas {:?}",
                        differing(top, st),
                        differing(bottom, sb)
                    );
                }
            }
        }
    }
    if let Some((path, start)) = polys_log.as_deref().and_then(|v| v.split_once(';')) {
        let start: i64 = start.parse().expect("départ");
        let game = crate::polys::read_game(
            &std::fs::read_to_string(repo_root().join(path)).expect("carnet"),
        );
        eprintln!(
            "POLYS : {} listes à nous, {} relevées",
            our_lists.len(),
            game.len()
        );
        for (&n, list) in &game {
            let n = n + start;
            for (image, ours) in our_lists.iter().filter(|(i, _)| (n - 4..=n).contains(i)) {
                let r = crate::polys::compare(n, list, ours);
                eprintln!(
                    "POLYS {n} (tour {image}) : {} / {} identiques, {} à nous ; manquent {:?} ; en trop {:?}",
                    r.identical, r.game, r.ours, r.missing, r.extra
                );
                for e in r
                    .errors
                    .iter()
                    .filter(|e| std::env::var("HADRON_BLOCK").map_or(true, |b| e.contains(&b)))
                    .take(2)
                {
                    eprintln!("    {e}");
                }
                for (name, g, o) in crate::polys::block_boxes(list, ours) {
                    if g != o {
                        eprintln!("    cadre {name} : jeu {g:?}, nous {o:?}");
                    }
                }
            }
        }
    }
    eprintln!(
        "{dir} ({commander}) : {} tours, {} tours de combat à la logique identique, {} images \
         identiques, {} d'un tour irrégulier, {} différentes ; plages {:?}",
        events.len(),
        tally.logic,
        tally.same,
        tally.irregular,
        tally.differ.len(),
        runs(&tally.differ)
    );
    Some(tally)
}

/// Juge la séance de `f` : chaque image du jeu identique à notre dessin, hors des tours
/// irréguliers de la console et des plages `known` (première, dernière, raison).
pub(crate) fn judge(f: &StoryFight, shift: i64, known: &[(i64, i64, &str)]) {
    let Some(t) = replay(f, shift, None) else {
        return;
    };
    assert!(t.logic > 0 && t.same > 0, "rien de comparé");
    let unknown: Vec<i64> = t
        .differ
        .iter()
        .copied()
        .filter(|n| !known.iter().any(|k| (k.0..=k.1).contains(n)))
        .collect();
    assert!(
        unknown.is_empty(),
        "images différentes : {:?}",
        runs(&unknown)
    );
}

const fn dream(dir: &'static str, help: Help) -> StoryFight {
    StoryFight {
        dir,
        commander: "eve001",
        rules: "sys_dream",
        help,
        mission: None,
    }
}

pub(crate) const fn battle(dir: &'static str, commander: &'static str) -> StoryFight {
    StoryFight {
        dir,
        commander,
        rules: "sys_battle",
        help: Help::FoeOneHp,
        mission: None,
    }
}

/// Le rêve, l'adversaire à 1 PV.
pub(crate) const DREAM: StoryFight = dream("traces/story/day1/fights/w2000/out/", Help::FoeOneHp);

/// Le rêve, l'adversaire à 1 PV : du READY au blanc de la fin, après son KO (999 images).
#[test]
#[ignore = "juge de d5 (≈ 5 s)"]
fn the_dream_looks_like_the_game() {
    judge(&DREAM, 0, &[]);
}

/// Le rêve entier, sans l'aide : jusqu'à notre KO (2 228 images).
#[test]
#[ignore = "juge de d5 (≈ 5 s)"]
fn the_whole_dream_looks_like_the_game() {
    judge(
        &dream("traces/story/day1/dream/w2000/out/", Help::None),
        0,
        &[],
    );
}

/// Le rêve tenu 30 s (nos PV gardés) : la fin du temps, en fondu, sans « TIME UP »
/// (2 437 images).
#[test]
#[ignore = "juge de d5 (≈ 5 s)"]
fn the_timed_out_dream_looks_like_the_game() {
    judge(
        &dream("traces/story/day1/timeup/w2000/out/", Help::KeepOurs),
        0,
        &[(
            4207,
            4207,
            "l'échange des tampons 3D demandé à la ligne 179, la puce chargée (explosion, 16 \
             missiles) : vu une image plus tard ; délai de la puce, non imité [HYPOTHÈSE, hors d'atteinte : minutage de la console]",
        )],
    );
}

/// Les restes connus des cinq combats (cliquet du 2026-12-05 : les plages ne doivent que
/// rétrécir).
// décision : cliquet ; reste la première image de la scène de fin de cmd005 (les transferts du
// chargement, défaut de la console non imité).
pub(crate) const LOAD_DMA: &str = "scène de fin, première image : l'arène sans textures et le haut de l'écran du bas, la grosse file de transferts du chargement (0x25730 octets) encore en cours pendant l'affichage (retard du matériel, non imité)";

/// Les cinq combats `sys_battle` du jour 1 (l'adversaire à 1 PV) : la page *Enemy*, l'écran
/// d'avant-combat, le combat, la scène de fin.
#[test]
#[ignore = "juge de d5"]
fn the_cmd001_fight_looks_like_the_game() {
    judge(
        &battle("traces/story/day1/fights/w24000/out/", "cmd001"),
        0,
        &[],
    );
}

#[test]
#[ignore = "juge de d5"]
fn the_cmd002_fight_looks_like_the_game() {
    judge(
        &battle("traces/story/day1/fights/w33000/out/", "cmd002"),
        0,
        &[],
    );
}

#[test]
#[ignore = "juge de d5"]
fn the_cmd004_fight_looks_like_the_game() {
    judge(
        &battle("traces/story/day1/fights/w38000/out/", "cmd004"),
        0,
        &[],
    );
}

#[test]
#[ignore = "juge de d5"]
fn the_cmd005_fight_looks_like_the_game() {
    judge(
        &battle("traces/story/day1/fights/w42000/out/", "cmd005"),
        0,
        &[(45013, 45013, LOAD_DMA)],
    );
}

#[test]
#[ignore = "juge de d5"]
fn the_cmd006_fight_looks_like_the_game() {
    judge(
        &battle("traces/story/day1/fights/w47000/out/", "cmd006"),
        0,
        &[],
    );
}

/// Témoin : nos images comparées à celles du jeu décalées d'une image, le juge échoue (il voit
/// bien le moment de chaque dessin).
#[test]
#[ignore = "témoin de d5 (≈ 5 s)"]
#[should_panic(expected = "images différentes")]
fn a_one_frame_shift_breaks_the_dream() {
    if crate::files::rom().is_none() || trace(format!("{}garage.log", DREAM.dir)).is_none() {
        panic!("images différentes (ROM ou relevé absents : témoin sans objet)");
    }
    judge(&DREAM, 1, &[]);
}

/// Le panneau des touches du rêve (`hadron_client::key_panel`) contre l'état 2D relevé à
/// l'image 2241 (`traces/story/day1/dream2d/`) : l'OAM du bas (cases visibles), les lettres
/// dans la mémoire des sprites, l'écran du bas de la capture.
#[test]
fn the_key_panel_matches_the_dream_state() {
    let Some(rom) = crate::files::rom() else {
        return;
    };
    let dir = repo_root().join("traces/story/day1/dream2d/c1/out/map_2241");
    let (Ok(oam), Ok(obj), Ok(shot)) = (
        std::fs::read(dir.join("oam.bin")),
        std::fs::read(dir.join("obj_b.bin")),
        image::open(dir.join("shot.png")),
    ) else {
        eprintln!("état 2D du rêve absent : test ignoré.");
        return;
    };
    let panel = hadron_assets::load_key_panel(rom, 0).expect("panneau");
    eprintln!("étiquettes : {:?}", panel.labels);
    let screen = hadron_client::key_panel::KeyPanelScreen::new(&panel);
    let ours = screen.oam().to_bytes();
    for k in 0..128 {
        let theirs = &oam[0x400 + 8 * k..0x400 + 8 * k + 6];
        let mine = &ours[8 * k..8 * k + 6];
        // (Une case cachée : en y = 192, hors de l'écran, le reste sans effet.)
        let hidden = |e: &[u8]| e[0] == 0xC0 && e[1] & 3 == 0;
        if !(hidden(theirs) && hidden(mine)) {
            assert_eq!(mine, theirs, "case d'OAM {k}");
        }
    }
    let letters = 0x360 * 128..0x390 * 128;
    let same = screen.obj_vram()[letters.clone()]
        .iter()
        .zip(&obj[letters])
        .filter(|(a, b)| a == b)
        .count();
    assert_eq!(same, 0x30 * 128, "les lettres dans la mémoire des sprites");
    let shot = shot.to_rgba8().into_raw();
    let bottom = screen.draw(0x8001);
    let differ = bottom
        .chunks(4)
        .zip(shot[256 * 192 * 4..].chunks(4))
        .filter(|(a, b)| a[..3] != b[..3])
        .count();
    assert_eq!(differ, 0, "pixels du bas différents de la capture");
}
