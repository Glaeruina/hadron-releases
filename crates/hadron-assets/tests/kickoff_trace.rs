//! L'arbitre du lancement contre le jeu (EXP-034, palier 6) : les cinq lancements du relevé 10
//! (`tools/bizhawk-lua/launch_film.lua`).
//!
//! Notre arbitre (`hadron_sim::kickoff::Kickoff`) part de l'état relevé au premier tour de
//! l'intro (les deux Robos, les deux caméras ; le canon neuf), puis joue **seul**, tour après
//! tour, avec ce que le film donne de l'extérieur : les boutons tenus (lignes `P0`), les touches
//! données au canon (lignes `I`) et le générateur avant le premier dé (lignes `D` : l'IA du jeu
//! y tire après les deux dés, Phase 10). À chaque tour, comparés au jeu : la phase, l'état du
//! canon, les deux Robos au début du tour, chaque dé à l'entrée de sa mise à jour (tous ses
//! champs), les deux caméras à la sortie de leur pas.
//!
//! Phases 3 et 4 (pas 6a3) : les deux Robos aussi à l'entrée du pas du combat (lignes `R…P`) ;
//! les boutons qu'un Robo lit dans son dé sont sur la photo du tour suivant (relevé 6). Un Robo
//! sorti se bat (`UpdateRobo`, hors de l'arbitre) : comparé une fois encore au tour qui suit sa
//! sortie, puis sa position est prise au relevé (les caméras la cadrent). Jusqu'au premier tour
//! de la phase 5 compris.
//!
//! Les films relevés avec le micro (`sound_film.lua`, EXP-057, pas 2d2 : lignes `s…`) : à
//! chaque tour, les sons de l'arbitre (canon, dés, dés qui s'ouvrent, Robos qui en sortent)
//! sont aussi ceux du jeu, dans l'ordre.
//!
//! Sans ROM ou sans `traces/launch_film.log`, le test l'annonce et s'arrête.

use crate::common;

use common::{
    Bytes, C_WORDS, Dump, E_WORDS, camera_from, camera_observed, camera_params, camera_words,
    die_differences, hex, rider_from,
};
use hadron_fx::Fx32;
use hadron_fx::Vec3;
use hadron_sim::ai::{AimBounds, Brain, Situation};
use hadron_sim::camera::Camera;
use hadron_sim::kickoff::{Announce, Body, Fighters, Kickoff, Moment, Phase, Setting};
use hadron_sim::launch::Launcher;
use hadron_sim::rider::Rider;
use hadron_sim::sound::{Music, RoboSound, SoundRequest, StageSound};
use hadron_sim::{Buttons, Rand};

use crate::files::{repo_root, rom};

/// Les corps des deux Robos du vrai combat.
const BODIES: [&str; 2] = ["SP_07", "TF_01"];

/// Tailles des corps (`body + 0x248`) : `SP_07` (3,5), `TF_01` (6,0).
const SIZES: [Fx32; 2] = [Fx32::from_raw(0x3800), Fx32::from_raw(0x6000)];

/// Le pas du combat tel que le film le donne ([`Fighters`]).
struct FromFilm {
    rand: Rand,
    held: [u16; 2],
    hits: [i16; 2],
    places: [Vec3; 2],
}

impl Fighters for FromFilm {
    fn rand(&mut self) -> &mut Rand {
        &mut self.rand
    }
    fn in_die(&mut self, i: usize, _: &[Rider; 2]) -> (u16, i16) {
        (self.held[i], self.hits[i])
    }
    fn fight(&mut self, i: usize, _: &[Rider; 2], _: &[Camera; 2]) -> Vec3 {
        self.places[i]
    }
}

/// Un tour de boucle relevé : ses lignes, dans l'ordre.
#[derive(Default)]
struct Turn<'a> {
    image: &'a str,
    phase: i32,
    /// L'état du canon au début du tour (`None` avant son premier appel).
    stage: Option<i32>,
    start: Vec<&'a [&'a str]>,
    step: Vec<&'a [&'a str]>,
    held: Option<[Buttons; 2]>,
    touches: Option<[Buttons; 2]>,
    dice: Vec<&'a [&'a str]>,
    cameras_in: Vec<&'a [&'a str]>,
    cameras_out: Vec<&'a [&'a str]>,
    /// Les sons du lancement demandés pendant le tour (lignes `s…`, dans l'ordre).
    sounds: Vec<SoundRequest>,
    /// Le cerveau de l'adversaire, juste avant ce tour (ligne `AI`, `ai_launch.lua`, EXP-061).
    ai: Option<&'a [&'a str]>,
}

/// Les cases 0 à 5 du pupitre d'un Robo, celles du lancement (aucun autre code ne les joue).
fn launch_sound(case: &str) -> Option<RoboSound> {
    Some(match case {
        "0" => RoboSound::CannonTurnLow,
        "1" => RoboSound::CannonTurnHigh,
        "2" => RoboSound::CannonBounce,
        "3" => RoboSound::CannonTravel,
        "4" => RoboSound::BodyPullShort,
        "5" => RoboSound::BodyPullLong,
        _ => return None,
    })
}

/// Une ligne de son du film (`sound_hooks.lua`), si elle vient du lancement ; `music` : le
/// nom de la musique de l'arène (fiche + 0x70).
fn launch_request(f: &[&str], music: &str) -> Option<SoundRequest> {
    let robo = |who: &str| match who {
        "1" => 0,
        "2" => 1,
        other => panic!("pupitre inconnu : {other}"),
    };
    match f[0] {
        "sR" => Some(SoundRequest::Play {
            sound: launch_sound(f[4])?,
            robo: robo(f[3]),
        }),
        "sX" if f[3] == "RoboSeStop" || f[3] == "RoboSeStopArc" => {
            let (sound, robo, fade) = (
                launch_sound(f[5])?,
                robo(f[4]),
                f[6].parse().expect("fondu"),
            );
            Some(if f[3] == "RoboSeStop" {
                SoundRequest::Stop { robo, sound, fade }
            } else {
                SoundRequest::StopAll { robo, sound, fade }
            })
        }
        "sA" if f[4] == "5" => Some(SoundRequest::Stage(StageSound::CannonFire)),
        "sM" if f[3] == "SEQ_BATTLESTART" => Some(SoundRequest::Music(Music::BattleStart)),
        "sM" => {
            assert_eq!(f[3], music, "musique de l'arène");
            Some(SoundRequest::Music(Music::Arena))
        }
        _ => None,
    }
}

fn turns<'a>(scene: &str, lines: &'a [Vec<&'a str>], music: &str) -> Vec<Turn<'a>> {
    let mut out: Vec<Turn> = Vec::new();
    // Les sons d'avant le premier tour (la musique du départ) : rangés au premier.
    let mut early = Vec::new();
    // La ligne `AI` d'un tour vient juste avant sa ligne `T` (l'IA pense avant l'aiguillage).
    let mut ai = None;
    let buttons = |a: &str, b: &str| [a, b].map(|s| Buttons::from_bits(hex(s) as u16));
    for f in lines.iter().filter(|f| f.len() > 2 && f[1] == scene) {
        if f[0] == "T" {
            out.push(Turn {
                image: f[2],
                phase: f[4].parse().expect("phase"),
                stage: f[5].parse().ok(),
                sounds: std::mem::take(&mut early),
                ai: ai.take(),
                ..Turn::default()
            });
            continue;
        }
        if f[0] == "AI" {
            ai = Some(&f[..]);
            continue;
        }
        let Some(turn) = out.last_mut() else {
            if f[0].starts_with('s') {
                early.extend(launch_request(f, music));
            }
            continue;
        };
        match f[0] {
            "R" if f[3] == "T" => turn.start.push(&f[5..]),
            "R" => turn.step.push(&f[5..]),
            "P0" => turn.held = Some(buttons(f[3], f[4])),
            "I" => turn.touches = Some(buttons(f[4], f[5])),
            "D" => turn.dice.push(f),
            "C" => turn.cameras_in.push(f),
            "E" => turn.cameras_out.push(f),
            tag if tag.starts_with('s') => turn.sounds.extend(launch_request(f, music)),
            _ => {}
        }
    }
    out
}

/// Les films du lancement : le relevé 10 d'EXP-034 (`stage001`, cinq scènes), puis ceux du
/// relevé 2 d'EXP-036 dans d'autres arènes à cube (deux scènes chacune).
///
/// `stage033` (EXP-036, pas 3c) : il passe depuis que chaque objet de collision porte la
/// matrice de repos de son os (le tapis y est tourné de 15,5° ; notre tapis à plat freinait un
/// dé que le jeu laisse passer, image 3857) et que les objets qui suivent le décor sont posés
/// à leur image 0.
const FILMS: [(&str, &str, usize); 15] = [
    ("launch_film.log", "stage001", 5),
    // EXP-061 (`ai_launch.lua`) : les mêmes scènes, avec le cerveau de l'adversaire (`cmd002`)
    // à chaque tour : notre cerveau pense sur notre arbitre et doit rendre les mêmes boutons,
    // les mêmes tirages et les mêmes champs, jusqu'à la sortie de l'adversaire.
    ("launch_film_stage001_ai.log", "stage001", 5),
    // EXP-057, pas 2d2 (`sound_film.lua`) : les mêmes films, avec les sons (lignes `s…`). Pas
    // celui du bloc de `stage014` : notre Robo y est reposé à sa sortie (le son du bloc, au
    // combat, est vérifié ailleurs).
    ("launch_film_stage001_son.log", "stage001", 5),
    ("launch_film_stage016_son.log", "stage016", 1),
    // EXP-053, relevé 1 : `rien`, `toupie` et `chute` (type d'intro du canon imposé), avec ce
    // que `cube_draw.lua` a vu du canon, des effets et du dé ouvert à chaque tour
    // (`cube_draw/cube_draw.log`, lu à côté : voir `check_show`).
    ("launch_film_stage001_draw.log", "stage001", 3),
    // EXP-042, relevé 1 : les scènes `rien` et `a_intro`, avec le relevé des grands textes
    // (`banner/banner_launch.log`, lu à côté : voir `Banners`).
    ("launch_film_stage001_banner.log", "stage001", 2),
    ("launch_film_stage014.log", "stage014", 2),
    ("launch_film_stage016.log", "stage016", 2),
    ("launch_film_stage022.log", "stage022", 2),
    ("launch_film_stage033.log", "stage033", 2),
    ("launch_film_stage028.log", "stage028", 1),
    // EXP-053, relevé 2 (`cube_draw2.lua`) : la scène `gauche` dans quatre arènes à cube, avec
    // `cube_draw/cube_draw2.log` (sections `<arène>_gauche`).
    ("launch_film_stage001_draw2.log", "stage001", 1),
    ("launch_film_stage014_draw2.log", "stage014", 1),
    ("launch_film_stage022_draw2.log", "stage022", 1),
    ("launch_film_stage033_draw2.log", "stage033", 1),
];

/// EXP-061 (`ai_launch.lua`, `HADRON_PROFILE`) : les scènes `rien` et `gauche` de `stage001`,
/// l'adversaire avec un autre profil, échangé en mémoire : toutes les visées du canon (modes 0
/// à 5), les attentes 1 et 2, une visée sans correction (`sub085`).
const AI_PROFILES: [&str; 10] = [
    "cmd003", "cmd037", "cmd083", "cmd006", "sub072", "cmd001", "cmd051", "cmd050", "freEFA",
    "sub085",
];

#[test]
fn the_kickoff_follows_the_game() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let ai_films = AI_PROFILES.map(|p| format!("launch_film_stage001_ai_{p}.log"));
    let ai_films = ai_films.iter().map(|f| (f.as_str(), "stage001", 2));
    // Et `stage043` (acide) : la recherche des visées sûres y trouve un sol qui blesse.
    let ai_films = ai_films.chain([("launch_film_stage043_ai_cmd002.log", "stage043", 2)]);
    // EXP-062 : les films du combat contre l'IA du jeu (une scène `combat`, lancement compris).
    let ai_films = ai_films.chain([
        ("launch_film_stage001_ai_combat.log", "stage001", 1),
        ("launch_film_stage001_ai_combat_freHNG.log", "stage001", 1),
        ("launch_film_stage001_ai_combat_cmd145.log", "stage001", 1),
    ]);
    for (file, arena, scenes) in FILMS.into_iter().chain(ai_films) {
        let Ok(text) = std::fs::read_to_string(root.join("traces").join(file)) else {
            eprintln!("traces/{file} absent : arène {arena} sautée.");
            continue;
        };
        let banners = (file == "launch_film_stage001_banner.log")
            .then(|| std::fs::read_to_string(root.join("traces/banner/banner_launch.log")).ok())
            .flatten()
            .map(|t| Banners::read(&t));
        // Le relevé de la puce qui va avec le film, et le préfixe de ses sections.
        let (log, prefix) = if file == "launch_film_stage001_draw.log" {
            (Some("cube_draw.log"), String::new())
        } else if file.ends_with("_draw2.log") {
            (Some("cube_draw2.log"), format!("{arena}_"))
        } else {
            (None, String::new())
        };
        let shows =
            log.and_then(|l| std::fs::read_to_string(root.join("traces/cube_draw").join(l)).ok());
        check_film(
            rom,
            arena,
            &text,
            scenes,
            banners.as_ref(),
            shows.as_deref().map(|t| (t, prefix.as_str())),
        );
    }
}

/// Ce que le relevé des grands textes (EXP-042, `banner_probe.lua`) dit du lancement, par
/// scène : les appels de `HudStartAnim` (image, n) et, à chaque image où elle change, si l'OAM
/// du haut montre « YOU> » (une case non cachée aux tuiles de la cellule 87, 0x184).
struct Banners {
    scenes: Vec<BannerScene>,
}

/// Une scène du relevé des grands textes.
struct BannerScene {
    name: String,
    /// Les appels de `HudStartAnim` : (image, n).
    starts: Vec<(u32, u32)>,
    /// À chaque image où l'OAM change : (image, « YOU> » montré).
    yous: Vec<(u32, bool)>,
}

impl Banners {
    fn read(text: &str) -> Self {
        let mut scenes: Vec<BannerScene> = Vec::new();
        for line in text.lines() {
            let f: Vec<&str> = line.split(';').collect();
            match f[0] {
                "#" if f.get(1) == Some(&"scène") => scenes.push(BannerScene {
                    name: f[2].to_string(),
                    starts: Vec::new(),
                    yous: Vec::new(),
                }),
                "N" => {
                    if let Some(s) = scenes.last_mut() {
                        s.starts
                            .push((f[1].parse().unwrap(), f[2].parse().unwrap()));
                    }
                }
                "O" => {
                    let b: Vec<u8> = (0..f[2].len() / 2)
                        .map(|i| u8::from_str_radix(&f[2][2 * i..2 * i + 2], 16).unwrap())
                        .collect();
                    let you = (40..128).any(|k| {
                        let a0 = u16::from_le_bytes([b[8 * k], b[8 * k + 1]]);
                        let a2 = u16::from_le_bytes([b[8 * k + 4], b[8 * k + 5]]);
                        a0 != 0x00C0 && a2 & 0x3FF == 0x184
                    });
                    if let Some(s) = scenes.last_mut() {
                        s.yous.push((f[1].parse().unwrap(), you));
                    }
                }
                _ => {}
            }
        }
        Self { scenes }
    }

    /// La scène `name` : ses appels, et ses OAM (image → « YOU> » montré).
    fn scene(&self, name: &str) -> Option<&BannerScene> {
        self.scenes.iter().find(|s| s.name == name)
    }
}

/// Un film du lancement dans l'arène `arena`, avec `expected` scènes : le monde des
/// collisions, l'intro et la base du canon sont ceux que nomme sa fiche (EXP-036).
fn check_film(
    rom: &hadron_rom::Rom,
    arena: &str,
    text: &str,
    expected: usize,
    banners: Option<&Banners>,
    shows: Option<(&str, &str)>,
) {
    let layout = hadron_assets::load_stage(rom, arena).expect("fiche de l'arène");
    let world =
        hadron_assets::load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");
    // Les objets qui suivent l'animation du décor, posés à leur image 0 (elle n'avance qu'au
    // combat) : `stage033` (EXP-036, palier 3).
    let mut world = world;
    hadron_assets::load_arena_motion(rom, &layout.model, layout.belt_speed, &world)
        .expect("ce qui bouge")
        .apply(&mut world);
    let rig = hadron_assets::load_cannon_rig(rom).expect("canon");
    let intro = hadron_assets::load_intro_path(rom, layout.intro.as_deref().expect("intro"))
        .expect("trajet de l'intro");
    // La base du canon : le repère `nul_cannon` de l'arène (`[CRA][CONFIRMÉ EXP-036]`, quatre arènes), comparée à la
    // ligne `B` du relevé (`M + 0x00`) quand il y en a une.
    let base = layout.marker("nul_cannon").expect("nul_cannon").raw();
    let clips = BODIES.map(|b| hadron_assets::load_body_clips(rom, b).expect("animations"));
    let rigs = BODIES.map(|b| hadron_assets::load_body_rig(rom, b).expect("squelette"));
    let scales = BODIES.map(|b| {
        hadron_assets::load_model_scale(rom, &format!("perform/body/{b}.bin")).expect("échelle")
    });
    let markers = BODIES.map(|b| {
        let sheet =
            hadron_assets::plain_file(rom, &format!("perform/body/{b}.bin")).expect("fiche");
        i16::from_le_bytes([sheet[0x184], sheet[0x185]])
    });
    // L'affichage du canon (EXP-053) : ses tables, la longueur de l'animation de la traînée.
    let tables = hadron_assets::load_cannon_intro(rom).expect("tables du canon");
    let trail = hadron_assets::load_trail_frames(rom).expect("animation de la traînée");
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut scenes: Vec<&str> = Vec::new();
    for f in &lines {
        if f.len() > 1 && f[0] != "#" && !scenes.contains(&f[1]) {
            scenes.push(f[1]);
        }
    }
    assert_eq!(scenes.len(), expected, "{arena} : nombre de scènes");
    for f in lines.iter().filter(|f| f[0] == "B") {
        let game: Vec<i32> = f[3..6].iter().map(|v| v.parse().expect("base")).collect();
        assert_eq!(game, base, "{arena}, {} : base du canon", f[1]);
    }

    for scene in scenes {
        let turns = turns(scene, &lines, layout.music.as_deref().unwrap_or(""));
        let first = &turns[0];
        assert_eq!(
            first.start.len(),
            2,
            "{arena}, {scene} : les deux Robos au premier tour"
        );
        // La caméra du joueur 1 est appelée la première (`monde + 0x9258`).
        let riders = [0, 1].map(|n| rider_from(&Bytes::robo(first.start[n])));
        // Au premier tour de l'intro, chaque Robo est sur son repère (EXP-036, relevé 2) :
        // ce que le client pose (`LaunchSite`).
        for (rider, marker) in riders.iter().zip(["nul_1p", "nul_2p"]) {
            assert_eq!(
                rider.position,
                layout.place(marker),
                "{arena}, {scene} : départ sur {marker}"
            );
        }
        let cameras = [0, 1].map(|i| camera_from(&camera_words(first.cameras_in[i], C_WORDS)));
        // La hauteur visée de chaque Robo : le champ A.h de la ligne `C` de sa caméra.
        let heights =
            [0, 1].map(|i| Fx32::from_raw(first.cameras_in[i][14].parse().expect("hauteur")));
        let setting = Setting {
            world: Some(&world),
            intro: &intro,
            camera: camera_params(first.cameras_in[0]),
            bodies: [0, 1].map(|n| Body {
                rig: &rigs[n],
                clips: &clips[n],
                scale: scales[n],
                marker: markers[n],
            }),
        };
        // Le type d'intro : celui qu'impose le relevé (« #;scène;image;intro tiré -> imposé »),
        // sinon 0, le seul que le jeu ait tiré dans nos relevés.
        let kind = lines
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
        let launcher = Launcher::new(SIZES)
            .with_rig(rig)
            .with_base(base)
            .with_intro(kind, tables)
            .with_trail_frames(trail);
        // Les lignes de `cube_draw.lua` de cette scène (« tag;image;scène;… »).
        let section = shows.map(|(_, prefix)| format!("{prefix}{scene}"));
        let scene_shows: Vec<Vec<&str>> = shows
            .map(|(t, _)| {
                t.lines()
                    .map(|l| l.split(';').collect::<Vec<&str>>())
                    .filter(|f| f.len() > 3 && Some(f[2]) == section.as_deref())
                    .filter(|f| matches!(f[0], "G" | "X" | "O"))
                    .collect()
            })
            .unwrap_or_default();
        let mut shown = 0;
        let mut kickoff = Kickoff::new(launcher, riders, cameras, heights);

        let (mut dice, mut views, mut robos) = (0, 0, 0);
        // Un film relevé avec le micro (EXP-057) : les sons comparés à chaque tour.
        let heard = lines
            .iter()
            .any(|f| f.len() > 1 && f[1] == scene && f[0].starts_with('s'));
        let mut sounds = 0;
        let mut cannon_from = None;
        // Un Robo sorti, déjà comparé au tour qui suit sa sortie : le combat le reprend.
        let mut handed_over = [false; 2];
        let mut fight_from = None;
        let (mut announced, mut yous, mut lit) = (0, 0, 0);
        // Le cerveau de l'adversaire, si le film relève le sien : TF_01 (`cmd002`, EXP-058), ou
        // le profil que le relevé impose (« #;scène;image;profil;ancien>nouveau »).
        let profile = lines
            .iter()
            .filter(|f| f.len() > 4 && f[0] == "#" && f[1] == scene && f[3] == "profil")
            .find_map(|f| f[4].split('>').nth(1))
            .unwrap_or("cmd002");
        let mut brain = turns
            .iter()
            .any(|t| t.ai.is_some())
            .then(|| Brain::new(hadron_assets::load_ai_profile(rom, profile).expect("profil")));
        let mut thoughts = 0;
        // Le générateur après les dés du tour d'avant, tant que la boucle est fermée.
        let (mut chain, mut closed) = (None, false);
        // Nos touches telles que le Robo les garde (`S + 0x3AC0`), lues par la visée en mode 4 :
        // recopiées à chaque tour de la phase 1 (le canon), nulles sinon (EXP-061).
        let mut copied = Buttons::NONE;
        for (k, turn) in turns.iter().enumerate() {
            let at = format!("{arena}, {scene} image {}", turn.image);
            assert_eq!(kickoff.phase.code(), turn.phase, "{at} : phase");
            if let Some(stage) = turn.stage {
                let ours = kickoff.launcher.stage.code();
                assert_eq!(ours, stage, "{at} : état du canon");
            }
            for ((n, words), (rider, done)) in turn
                .start
                .iter()
                .enumerate()
                .zip(kickoff.riders.iter_mut().zip(&mut handed_over))
            {
                let game = rider_from(&Bytes::robo(words));
                if *done {
                    // `UpdateRobo` l'a fait avancer (sa place vient du film : `FromFilm`).
                    continue;
                }
                assert_eq!(*rider, game, "{at} : Robo {} différent", n + 1);
                robos += 1;
                if game.aboard == 3 {
                    *done = true;
                }
            }
            if turn.phase == Phase::Fight.code() {
                // Nos caméras telles que le combat les reprend : à l'entrée de leur premier pas
                // de combat (la vitesse du lacet, donnée à la fin du tour d'avant, comprise).
                for (i, f) in turn.cameras_in.iter().enumerate() {
                    let game = camera_observed(&camera_from(&camera_words(f, C_WORDS)));
                    let ours = camera_observed(&kickoff.cameras[i]);
                    assert_eq!(ours, game, "{at} : caméra {} au départ du combat", i + 1);
                    views += 1;
                }
                fight_from = Some(turn.image);
                break;
            }
            if turn.phase == Phase::Cannon.code() && cannon_from.is_none() {
                cannon_from = Some(turn.image);
            }
            // Ce que le film donne au pas du combat : le générateur avant le premier dé ; les
            // boutons qu'un Robo lit dans son dé (sur la photo du début du tour suivant) et sa
            // case « coup reçu » (à l'entrée du pas) ; la place d'un Robo sorti après son pas
            // (le début du tour suivant).
            let next = |n: usize| {
                turns
                    .get(k + 1)
                    .and_then(|t| t.start.get(n))
                    .map(|w| Bytes::robo(w))
            };
            let mut film = FromFilm {
                rand: turn
                    .dice
                    .first()
                    .map_or(Rand::from_seed(0), |f| Rand::from_seed(hex(f[4]))),
                held: [0, 1].map(|n| next(n).map_or(0, |b| b.u16(0x3AC0))),
                hits: [0, 1].map(|n| {
                    turn.step
                        .get(n)
                        .map_or(0, |w| Bytes::robo(w).u16(0x376) as i16)
                }),
                places: [0, 1].map(|n| next(n).map_or(Vec3::ZERO, |b| b.vec(0x70))),
            };
            // L'horloge des dés qui s'ouvrent avant les Robos de ce tour (EXP-053).
            let mut clocks_before = [0; 2];
            let mut drawn = None;
            let mut watch = |moment: Moment| match moment {
                Moment::Cameras(cameras) => {
                    for (i, f) in turn.cameras_out.iter().enumerate() {
                        let game = camera_observed(&camera_from(&camera_words(f, E_WORDS)));
                        let ours = camera_observed(&cameras[i]);
                        assert_eq!(ours, game, "{at} : caméra {} différente", i + 1);
                        views += 1;
                    }
                }
                Moment::Dice(launcher) => {
                    clocks_before = launcher.dice.map(|d| d.open_clock);
                    for f in &turn.dice {
                        let index: usize = f[3].parse().expect("dé");
                        let gaps = die_differences(&launcher.dice[index], &Dump::parse(&f[5..]));
                        assert!(gaps.is_empty(), "{at} : dé {index} différent : {gaps:#?}");
                        dice += 1;
                    }
                }
                Moment::Shown(launcher) => drawn = Some(*launcher),
                Moment::Step(riders) => {
                    for (n, words) in turn.step.iter().enumerate() {
                        let game = rider_from(&Bytes::robo(words));
                        if game.aboard == 3 && riders[n].aboard == 3 {
                            continue;
                        }
                        assert_eq!(riders[n], game, "{at} (pas) : Robo {} différent", n + 1);
                        robos += 1;
                    }
                }
            };
            // L'IA pense avant l'arbitre : sur l'état de notre arbitre. En boucle fermée : le
            // générateur n'est pris au jeu qu'une fois (puis il passe de l'IA aux dés et des dés
            // à l'IA), et les touches de l'adversaire sont les siennes ; dehors, l'adversaire se
            // bat (10.4) : le film reprend la main.
            let mut held = turn.held.unwrap_or([Buttons::NONE; 2]);
            let mut touches = turn.touches.unwrap_or([Buttons::NONE; 2]);
            if let (Some(brain), Some(f)) = (&mut brain, turn.ai) {
                let aboard = kickoff.riders[1].aboard;
                if aboard != 3 {
                    // Notre Robo sorti se bat (tirs : tirages du jeu que ce test ne fait pas) :
                    // le générateur est repris au film (EXP-062, scène `combat`).
                    if kickoff.riders[0].aboard == 3 {
                        chain = None;
                    }
                    let mut rand = chain.unwrap_or(Rand::from_seed(hex(f[3])));
                    assert_eq!(rand.state(), hex(f[3]), "{at} : générateur avant l'IA");
                    let situation = match aboard {
                        0 => Situation::Cannon {
                            launcher: &kickoff.launcher,
                            player: 1,
                            world: setting.world,
                            other_held: copied,
                        },
                        1 => Situation::Flying,
                        _ => Situation::InDie,
                    };
                    let pad = brain.think(situation, &mut rand);
                    let word = |at: usize| hex(f[7 + at / 4]);
                    assert_eq!(
                        pad.bits(),
                        (word(0x6EC) & 0xFFFF) as u16,
                        "{at} : boutons de l'IA"
                    );
                    assert_eq!(rand.state(), hex(f[4]), "{at} : générateur après l'IA");
                    assert_eq!(
                        brain.aim_index as u32,
                        word(0x6C0),
                        "{at} : case de la croix"
                    );
                    assert_eq!(
                        brain.aim_hold as u32,
                        word(0x6C4),
                        "{at} : tours de la case"
                    );
                    let half = |w: u32| [w as u16 as i16, (w >> 16) as u16 as i16];
                    let ([pitch_lo, pitch_hi], [yaw_lo, yaw_hi]) =
                        (half(word(0x6CC)), half(word(0x6D0)));
                    let game = AimBounds {
                        pitch_hi,
                        pitch_lo,
                        yaw_hi,
                        yaw_lo,
                    };
                    assert_eq!(brain.bounds, game, "{at} : visées sûres");
                    thoughts += 1;
                    film.rand = rand;
                    film.held[1] = pad.bits();
                    held[1] = pad;
                    touches[1] = pad;
                    closed = true;
                } else {
                    closed = false;
                }
            }
            kickoff.tick_watched(&setting, held, touches, &mut film, &mut watch);
            chain = closed.then_some(film.rand);
            copied = if turn.phase == Phase::Cannon.code() {
                touches[0]
            } else {
                Buttons::NONE
            };
            if heard {
                assert_eq!(kickoff.sounds, turn.sounds, "{at} : sons du lancement");
                sounds += turn.sounds.len();
            }
            // EXP-053 : le canon, les effets et le dé ouvert tels que le jeu va les dessiner.
            if !scene_shows.is_empty() {
                let begin: u32 = turn.image.parse().expect("image");
                let end = turns
                    .get(k + 1)
                    .map_or(u32::MAX, |t| t.image.parse().expect("image"));
                // Chaque ligne `X` ou `O` va avec la dernière ligne `G` qui la précède (le même
                // tour : `CubesRefresh`, puis `CubeOpenClock`), et c'est l'image de cette ligne
                // `G` qui choisit le tour (une ligne `O` peut tomber après le début du tour
                // suivant, quand un tour déborde).
                let mut group_image = 0;
                let here: Vec<&Vec<&str>> = scene_shows
                    .iter()
                    .filter(|f| {
                        if f[0] == "G" {
                            group_image = f[1].parse::<u32>().expect("image");
                        }
                        (begin..end).contains(&group_image)
                    })
                    .collect();
                let drawn = drawn.as_ref().expect("gestionnaire rafraîchi");
                shown += check_show(&at, drawn, &kickoff.launcher, &here, clocks_before);
            }
            // EXP-042 : le grand texte de ce tour (un appel de `HudStartAnim` entre le début de
            // ce tour et celui du suivant) et « YOU> » (dans l'OAM vue juste après ce tour : le
            // collage du tour se voit 2 images plus tard, donc à « début du suivant + 1 »).
            if let (
                Some(BannerScene {
                    starts, yous: oams, ..
                }),
                Some(next),
            ) = (banners.and_then(|b| b.scene(scene)), turns.get(k + 1))
            {
                let begin: u32 = turn.image.parse().expect("image");
                let end: u32 = next.image.parse().expect("image");
                let theirs = starts
                    .iter()
                    .find(|(f, _)| (begin..end).contains(f))
                    .map(|&(_, n)| n);
                let ours = kickoff.announce.map(|a| match a {
                    Announce::Ready => 0,
                    Announce::Countdown => 2,
                });
                assert_eq!(ours, theirs, "{at} : grand texte (n de HudStartAnim)");
                announced += usize::from(theirs.is_some());
                let seen = end + 1;
                let covered = oams.first().is_some_and(|o| o.0 <= seen)
                    && oams.last().is_some_and(|o| o.0 >= seen);
                if covered {
                    let shown = oams.iter().rev().find(|o| o.0 <= seen).expect("OAM").1;
                    assert_eq!(kickoff.you.is_some(), shown, "{at} : « YOU> »");
                    yous += 1;
                    lit += usize::from(shown);
                }
            }
        }
        if banners.is_some() {
            eprintln!(
                "{arena}, {scene} : {announced} grands textes au bon tour, « YOU> » juste sur {yous} tours (allumé sur {lit})"
            );
        }
        assert_eq!(
            kickoff.phase,
            Phase::Fight,
            "{arena}, {scene} : phase 5 jamais atteinte"
        );
        if !scene_shows.is_empty() {
            eprintln!(
                "{arena}, {scene} (intro {kind}) : canon, effets et dés ouverts identiques au jeu sur {shown} tours"
            );
            assert!(
                shown > 300,
                "{arena}, {scene} : trop peu de tours comparés ({shown})"
            );
        }
        eprintln!(
            "{arena}, {scene} : identiques au jeu jusqu'au combat : {robos} Robos, {dice} dés, {views} caméras, {sounds} sons ; canon dès {cannon_from:?}, combat dès {fight_from:?}"
        );
        if heard {
            assert!(sounds > 0, "{arena}, {scene} : aucun son comparé");
        }
        if brain.is_some() {
            eprintln!(
                "{arena}, {scene}, profil {profile} : IA identique au jeu sur {thoughts} tours (boutons, générateur, champs)"
            );
            assert!(
                thoughts > 100,
                "{arena}, {scene} : trop peu de tours de l'IA ({thoughts})"
            );
        }
    }
}

/// Un tour de `cube_draw.lua` (EXP-053) contre notre gestionnaire `drawn` tel qu'il est dessiné
/// (après son rafraîchissement) et `after` (après le tour, pour les dés ouverts) : la dernière
/// ligne `G` (le canon tel que `CubesRefresh` va le dessiner), les lignes `X` qui la suivent
/// (les effets, du plus récent au plus ancien) et les lignes `O` (le dé ouvert : horloge à
/// l'entrée de `CubeOpenClock`). `before` : l'horloge de chaque dé avant les Robos du tour.
/// Rend 1 si le tour avait une ligne `G`.
fn check_show(
    at: &str,
    launcher: &Launcher,
    after: &Launcher,
    here: &[&Vec<&str>],
    before: [i32; 2],
) -> usize {
    let Some(g_at) = here.iter().rposition(|f| f[0] == "G") else {
        return 0;
    };
    let g = here[g_at];
    let n = |i: usize| -> i32 { g[i].parse().expect("nombre") };
    let show = &launcher.show;
    assert_eq!(launcher.stage.code(), n(3), "{at} : état du canon (G)");
    assert_eq!(i32::from(launcher.ticks), n(4), "{at} : minuteur M + 0x44A");
    assert_eq!(
        i32::from(launcher.countdown),
        n(5),
        "{at} : décompte M + 0x44C"
    );
    assert_eq!(i32::from(launcher.intro_kind), n(6), "{at} : type d'intro");
    assert_eq!(
        show.position.raw(),
        [n(7), n(8), n(9)],
        "{at} : place du canon"
    );
    assert_eq!(
        launcher.base,
        [n(10), n(11), n(12)],
        "{at} : repos du canon"
    );
    assert_eq!(i32::from(show.rot_y), n(13), "{at} : rotation du canon");
    assert_eq!(show.scale, [n(14), n(15), n(16)], "{at} : échelle du canon");
    let [b1, b2] = &launcher.barrels;
    let aims = [b1.pitch, b1.yaw, b2.pitch, b2.yaw].map(i32::from);
    assert_eq!(aims, [n(18), n(19), n(20), n(21)], "{at} : visées");
    let recoils = [b1.recoil, b2.recoil].map(|r| format!("{:08X}", r.to_bits()));
    assert_eq!(recoils, [g[22], g[23]], "{at} : reculs (flottants)");
    assert_eq!(b1.squash, [n(24), n(25), n(26)], "{at} : écrasement 1");
    assert_eq!(b2.squash, [n(27), n(28), n(29)], "{at} : écrasement 2");

    // Les effets : les lignes `X` qui suivent la ligne `G`.
    let game: Vec<&Vec<&str>> = here[g_at + 1..]
        .iter()
        .take_while(|f| f[0] == "X")
        .copied()
        .collect();
    let ours: Vec<_> = launcher.effects.iter().collect();
    assert_eq!(ours.len(), game.len(), "{at} : nombre d'effets");
    for (i, (e, f)) in ours.iter().zip(&game).enumerate() {
        let v = |k: usize| -> i32 { f[k].parse().expect("nombre") };
        let fields = (
            e.kind.code(),
            i32::from(e.life),
            e.frame,
            e.scale,
            e.position.raw(),
        );
        let theirs = (v(4), v(5), v(6), v(7), [v(8), v(9), v(10)]);
        assert_eq!(
            fields, theirs,
            "{at} : effet {i} (genre, vie, image, échelle, place)"
        );
        if e.kind == hadron_sim::launch::Puff::Smoke {
            assert_eq!(
                e.velocity.raw(),
                [v(11), v(12), v(13)],
                "{at} : vitesse {i}"
            );
        }
    }

    // Le dé ouvert : un appel de `CubeOpenClock` pour un joueur, c'est son horloge qui avance.
    for (p, die) in after.dice.iter().enumerate() {
        let call = here
            .iter()
            .find(|f| f[0] == "O" && f[3] == p.to_string().as_str());
        match call {
            Some(f) => {
                let entry: i32 = f[4].parse().expect("horloge");
                assert_eq!(
                    before[p], entry,
                    "{at} : horloge du dé {p} avant l'ouverture"
                );
                let end = hadron_sim::die::OPEN_DIE_FRAMES << 12;
                assert_eq!(
                    die.open_clock,
                    (entry + 0x2000).min(end),
                    "{at} : horloge du dé {p}"
                );
            }
            None => assert_eq!(die.open_clock, before[p], "{at} : dé {p} ouvert à tort"),
        }
    }
    1
}
