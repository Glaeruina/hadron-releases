//! Le client de Hadron (Phase 5, sous-étape 4) : l'arène de test, son sol, les deux Robos
//! assemblés, filmés par la caméra du combat simulée par `hadron-sim`.
//!
//! Image : winit est le **cadre** (fenêtre, clavier), wgpu le **pinceau**, `hadron-sim`
//! l'**arbitre**. À chaque image de l'écran, on demande au métronome combien de pas de
//! combat sont dus (29,91 par seconde), on les fait faire à l'arbitre, puis on peint ce
//! qu'il voit.
//!
//! Lancement : `cargo run -p hadron-client -- [rom] [--body <corps>] [--gun gunNNN]
//! [--bomb bombNNN] [--pod podNNN] [--legs legNNN] [--handicap 25|50|75] [--one-hp ours|foe|both]
//! [--fusion | --fusion-full] [--arena stageNNN] [--cannon pop|toupie|chute] [--ai <fiche> [--ai-whole]]
//! [--film <relevé>]` (`--ai freHFA` : une autre fiche d'IA pour l'adversaire, aussi dans
//! le banc ; seule l'IA change, sauf avec `--ai-whole` : son Robo et son arène aussi) (ROM par défaut : `rom/cra-usa.nds` ; corps par défaut : `SP_07`,
//! celui des relevés ; `--body LR_01` en essaie un autre, ses fiches comprises, Phase 8,
//! sous-étape 1 ; `--gun`, `--bomb`, `--pod`, `--legs` : une autre pièce, par le nom de
//! fichier de sa fiche (`gun005`), `hadron_client::loadout`, sous-étape 7 ; `--handicap` : l'adversaire part avec 25, 50 ou 75 % de
//! PV en moins, EXP-033 ; `--one-hp` : option d'essai, notre Robo, l'adversaire ou les deux
//! partent avec 1 PV (voir vite la fin du combat, EXP-041 ; aussi dans le banc) ; `--fusion` :
//! la Fusion pure permise, jauge vide au départ (par défaut, comme les combats relevés du
//! jeu, elle ne l'est pas) ; `--fusion-full` : permise, jauge pleine (aussi dans le banc) ; `--arena stage001` : le lieu du vrai combat, contre `TF_01`, au lieu
//! de l'arène de test, `hadron_client::venue` ; toute autre fiche `perform/stage` (`--arena
//! stage027`) : posés sur les repères de départ, contre `SP_05` (EXP-036) ; dans `stage001`, sans film, le combat y commence par le
//! lancement depuis le cube : la croix vise le canon, Espace = A donne la puissance à la fin
//! du canon puis fait sortir plus vite du dé, `hadron_client::launch` ; `--cannon` : option
//! d'essai, l'apparition du canon imposée au lieu du tirage, EXP-053). Avec `--film`, le client rejoue un relevé BizHawk de l'arène de test
//! (`hadron_client::film`) : Espace = lecture / pause, Entrée = recommencer ; le clavier et
//! la manette ne jouent plus. Avec `--sync` en plus, chaque départ écrit un signal pour
//! BizHawk (`tools/bizhawk-lua/film_play.lua`), qui démarre le même relevé à la même image.
//! Avec `--film <relevé> --shots <dossier> [--against traces/shots/<scène>]`, pas de fenêtre :
//! chaque pas du film est photographié (256 × 192) et comparé aux captures de BizHawk
//! (`hadron_client::shots`, Phase 9), puis le programme s'arrête.
//! Commandes (clavier et manette) : voir `hadron_client::controls` ; ZQSD = croix,
//! Espace = A (saut, airdash en l'air), J = B (tir au pistolet, au sol ou en l'air ; Phase 7),
//! E = R (la bombe : tenir pour viser, la croix guide le curseur, relâcher pour lancer ;
//! Phase 8), A (AZERTY) = L (le pod : il part selon la croix, sinon vers l'adversaire ;
//! Phase 8), Tab = Select (vue de dessus ↔ vue REAR). L'image est celle du
//! rastériseur logiciel, identique au jeu (ADR-0012).
//! F1 montre ou cache le plan des collisions de l'arène. F4 change la mise en page des deux écrans (l'un sur l'autre comme sur la console,
//! par défaut ; côte à côte ; le haut seul). F2 ouvre ou ferme le banc d'essai
//! (feature `bench`, ADR-0011 : le combat attend pendant ce temps). Échap ferme la fenêtre.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Context;
use gilrs::Gilrs;
use hadron_assets::{BattleSound, DirtLevels, OurParams};
use hadron_client::animation::{Actor, puppets_step};
use hadron_client::controls::{TOUCH_KEY, gamepad_buttons, gamepad_touching, keyboard_button};
use hadron_client::ending::Ending;
use hadron_client::film::film_training;
use hadron_client::render::Renderer;
use hadron_client::screen::{Layout, View};
use hadron_client::setup::{Fight, Setup, load_fight};
use hadron_client::software::SoftwareScene;
use hadron_client::speaker::Speaker;
use hadron_difftest::Film;
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::bout::{Phase, Verdict};
use hadron_sim::cadence::{FRAMES_PER_STEP, StepClock};
use hadron_sim::handicap::Handicap;
use hadron_sim::soul::SoulState;
use hadron_sim::sound::SoundRequest;
use hadron_sim::training::OneHp;
use hadron_sim::training::launch::{Launch, LaunchData};
use hadron_sim::training::{Poser, Training};
use hadron_sim::walk::Terrain;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

mod game_thread;
mod map_app;
mod settings_pane;
mod slot_window;

fn main() -> anyhow::Result<()> {
    // Les ingrédients d'abord (avant d'ouvrir la fenêtre) : une ROM absente ou un modèle
    // illisible s'annoncent tout de suite, avec un message clair.
    let mut rom_path = None;
    let mut film_path = None;
    // `--game` : le jeu depuis son écran-titre (EXP-068) au lieu du combat ; `--no-title` :
    // directement sur la carte de l'aventure (la ville du parc, EXP-065), pour les essais.
    let mut game = false;
    let mut no_title = false;
    // Les améliorations PC (ADR-0015) : le fichier de réglages à côté de l'exécutable (absent :
    // toutes éteintes), puis les options de la ligne de commande, qui en allument d'autres.
    let mut enhancements = hadron_client::enhancements::settings_path()
        .map(|path| hadron_client::enhancements::Enhancements::load(&path))
        .unwrap_or_default();
    // `--save` : la sauvegarde que lit la carte (défaut : `rom/cra-usa.sav`, EXP-066).
    let mut save_path = None;
    let mut slots: Option<PathBuf> = None;
    let mut slot: Option<usize> = None;
    let mut sync = None;
    // Les photos sans fenêtre (Phase 9, `hadron_client::shots`) : où les écrire, et le début
    // du chemin des captures de BizHawk à comparer.
    let mut shots_dir: Option<PathBuf> = None;
    let mut against: Option<String> = None;
    // Le réglage du combat : celui des relevés par défaut (arène `stage018`, `SP_07` équipé
    // de `gun001`, `bomb001`, `pod001`, `leg001`, sans handicap) ; chaque argument en
    // remplace une case. On ne garde que des noms : les fiches se lisent dans la ROM.
    let mut setup = Setup::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            // `slot` : la case du bon que l'argument remplit (une référence mutable vers un
            // de ses cinq champs) ; la valeur suit l'argument.
            flag @ ("--body" | "--gun" | "--bomb" | "--pod" | "--legs") => {
                let loadout = &mut setup.loadout;
                let (slot, example) = match flag {
                    "--body" => (&mut loadout.body, "LR_01"),
                    "--gun" => (&mut loadout.gun, "gun005"),
                    "--bomb" => (&mut loadout.bomb, "bomb002"),
                    "--pod" => (&mut loadout.pod, "pod002"),
                    _ => (&mut loadout.legs, "leg009"),
                };
                *slot = args
                    .next()
                    .with_context(|| format!("{flag} : nom d'une fiche attendu ({example}…)"))?;
            }
            "--handicap" => {
                // Les trois choix du jeu : « HP down 25% », « 50% », « 75% ».
                setup.handicap = match args.next().as_deref() {
                    Some("25") => Handicap::Down25,
                    Some("50") => Handicap::Down50,
                    Some("75") => Handicap::Down75,
                    other => anyhow::bail!("--handicap : 25, 50 ou 75 attendu (reçu {other:?})"),
                }
            }
            "--one-hp" => {
                // Option d'essai : partir avec 1 PV, pour voir vite la fin du combat.
                setup.one_hp = match args.next().as_deref() {
                    Some("ours") => OneHp {
                        ours: true,
                        foe: false,
                    },
                    Some("foe") => OneHp {
                        ours: false,
                        foe: true,
                    },
                    Some("both") => OneHp {
                        ours: true,
                        foe: true,
                    },
                    other => anyhow::bail!("--one-hp : ours, foe ou both attendu (reçu {other:?})"),
                }
            }
            "--fusion" => {
                // La Fusion pure permise (jauge vide au départ), comme un combat de l'histoire
                // qui l'a débloquée.
                setup.fusion.allowed = true;
            }
            "--fusion-full" => {
                // La Fusion pure permise, jauge pleine dès le départ.
                setup.fusion.allowed = true;
                setup.fusion.full = true;
            }
            "--cannon" => {
                // Option d'essai : l'apparition du canon (EXP-053) au lieu du tirage.
                setup.cannon_intro = match args.next().as_deref() {
                    Some("pop") => Some(0),
                    Some("toupie") => Some(1),
                    Some("chute") => Some(2),
                    other => {
                        anyhow::bail!("--cannon : pop, toupie ou chute attendu (reçu {other:?})")
                    }
                }
            }
            "--arena" => {
                setup.arena = args
                    .next()
                    .context("--arena : nom d'une arène attendu (stage001…)")?;
            }
            "--ai" => {
                // Option d'essai : une autre fiche d'IA pour l'adversaire (aussi dans le banc).
                setup.foe_ai = Some(
                    args.next()
                        .context("--ai : nom d'une fiche perform/commander attendu (freHFA…)")?,
                );
            }
            "--ai-whole" => {
                // Avec --ai : son Robo et son arène aussi, ceux de la fiche.
                setup.foe_whole = true;
            }
            "--film" => film_path = Some(args.next().context("--film : chemin du relevé attendu")?),
            "--game" => game = true,
            "--no-title" => no_title = true,
            "--autosave" => enhancements.autosave = true,
            // Amélioration PC : les emplacements de sauvegarde `<base>1.sav` à `<base>3.sav`,
            // choisis au lancement (avec `--game`, à la place de `--save`).
            "--slots" => {
                slots = Some(PathBuf::from(
                    args.next()
                        .context("--slots : début du chemin des emplacements attendu")?,
                ));
            }
            // L'emplacement (1 à 3) déjà choisi, dans le launcher : pas d'écran de choix.
            "--slot" => {
                let k = args.next().and_then(|k| k.parse().ok());
                let k = k.filter(|k| (1..=hadron_client::slot_picker::SLOTS).contains(k));
                slot = Some(k.context("--slot : numéro d'emplacement attendu (1 à 3)")? - 1);
            }
            "--save" => {
                save_path = Some(PathBuf::from(
                    args.next()
                        .context("--save : chemin de la sauvegarde attendu")?,
                ));
            }
            "--shots" => {
                shots_dir = Some(PathBuf::from(
                    args.next()
                        .context("--shots : dossier des photos attendu")?,
                ));
            }
            "--against" => {
                against = Some(args.next().context(
                    "--against : début du chemin des captures attendu (traces/shots/<scène>)",
                )?);
            }
            // Le signal de départ pour BizHawk (`tools/bizhawk-lua/film_play.lua`).
            "--sync" => {
                sync = Some(repo_file("traces/bizhawk/film_go.txt"));
            }
            _ => rom_path = Some(PathBuf::from(arg)),
        }
    }
    let rom_path = rom_path.unwrap_or_else(|| repo_file("rom/cra-usa.nds"));
    let bytes = std::fs::read(&rom_path)
        .with_context(|| format!("{} : ROM introuvable", rom_path.display()))?;
    // La ROM partagée (`Arc`, comme un `std::shared_ptr`) : le Garage y charge les Robos de sa
    // vitrine, la scène de fin y relit ses textures si la saleté a changé pendant le combat, le
    // commis du banc y lit les combats qu'il prépare.
    let mut rom = Rom::from_bytes(bytes)?;
    use_language(&mut rom, &rom_path, &mut enhancements);
    let rom = Arc::new(rom);
    if game && let Some(base) = &slots {
        return slot_window::run_slots(&rom, base, slot, !no_title, enhancements);
    }
    // La sauvegarde, pour la carte (la fiche du bas) et le combat (la saleté de départ).
    let save_path = save_path.unwrap_or_else(|| repo_file("rom/cra-usa.sav"));
    let save = read_save_file(&rom, &save_path)?;
    if game {
        return map_app::run(&rom, &save, &save_path, !no_title, enhancements);
    }
    // La même recette que le bouton « Lancer » du banc (`hadron_client::setup`). Une fiche
    // inconnue : l'erreur donne la liste des fiches de sa famille.
    setup.save = Some(std::sync::Arc::new(save));
    let mut fight = load_fight(&rom, &setup)?;
    // Un film rejoue un relevé fait sans le lancement depuis le cube (EXP-034).
    if film_path.is_some() {
        fight.launch_data = None;
        fight.opening = None;
    }
    // `Option<Result<…>>` → `Result<Option<…>>` (`transpose`) : une erreur de lecture du film
    // arrête tout de suite, l'absence de film n'est pas une erreur.
    let film = film_path
        .map(|path| -> anyhow::Result<FilmPlayer> {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("{path} : relevé introuvable"))?;
            let film = Film::parse(&text).with_context(|| format!("{path} : film illisible"))?;
            eprintln!(
                "film : {} pas ({path}). Espace = lecture / pause, Entrée = recommencer.",
                film.steps.len()
            );
            Ok(FilmPlayer {
                film,
                next: 0,
                playing: false,
                sync: sync.clone(),
            })
        })
        .transpose()?;

    // Les photos sans fenêtre : le film rejoué pas à pas, photographié, comparé, puis on
    // s'arrête (aucune fenêtre ouverte).
    if let Some(out) = shots_dir {
        let player = film.context("--shots demande un film (--film <relevé>)")?;
        let report =
            hadron_client::shots::shoot_and_compare(fight, &player.film, &out, against.as_deref())?;
        eprintln!("{} photos → {}", player.film.steps.len(), out.display());
        if let Some(report) = report {
            for (offset, found, mean) in &report.by_offset {
                eprintln!(
                    "décalage {offset:+} : {found} captures, {mean:.2} % de pixels différents"
                );
            }
            // Combien de pas ont trouvé leur meilleure capture à chaque décalage.
            for (offset, _, _) in &report.by_offset {
                let n = report.steps.iter().filter(|s| s.offset == *offset).count();
                if n > 0 {
                    eprintln!("meilleur décalage {offset:+} : {n} pas");
                }
            }
            let exact = report
                .steps
                .iter()
                .filter(|s| s.difference.differing == 0)
                .count();
            let mean = report
                .steps
                .iter()
                .map(|s| s.difference.percent())
                .sum::<f64>()
                / report.steps.len() as f64;
            eprintln!(
                "{exact} pas identiques sur {} ; {mean:.2} % de pixels différents en moyenne ; bilan → {}",
                report.steps.len(),
                out.join("report.txt").display()
            );
        }
        return Ok(());
    }

    // Les manettes : sans elles (pilote absent…), le clavier suffit ; on le dit et on continue.
    let gamepads = Gilrs::new()
        .inspect_err(|error| eprintln!("manettes indisponibles ({error}) : clavier seulement."))
        .ok();

    // Le banc d'essai : le catalogue lu une fois, le formulaire rempli avec notre réglage, et
    // le commis, à qui la ROM est confiée (partagée par un `Arc` avec ses fils d'exécution).
    #[cfg(feature = "bench")]
    let bench = (
        hadron_client::bench::Menu::new(
            hadron_client::bench::Catalog::read(&rom).context("catalogue du banc d'essai")?,
            setup,
        ),
        hadron_client::bench::Loader::new(Arc::clone(&rom)),
    );

    let event_loop = EventLoop::new()?;
    let mut app = App {
        rom,
        fight: Some(fight),
        film,
        #[cfg(feature = "bench")]
        bench: Some(bench),
        keys: Buttons::NONE,
        touch_key: false,
        gamepads,
        gpu: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    // Une erreur survenue pendant la boucle y est rangée : on la rend ici.
    app.error.map_or(Ok(()), Err)
}

/// L'application : le combat préparé (en attendant la carte graphique), puis la partie
/// graphique, vide tant que la fenêtre n'existe pas (winit ne permet de la créer qu'une fois
/// la boucle lancée, dans `resumed`).
struct App {
    rom: Arc<Rom>,
    /// Le combat lu dans la ROM, en attendant la carte graphique.
    fight: Option<Fight>,
    /// Le film à rejouer (`--film`), en attendant la carte graphique.
    film: Option<FilmPlayer>,
    /// Le formulaire du banc d'essai et son commis, en attendant la carte graphique.
    #[cfg(feature = "bench")]
    bench: Option<(hadron_client::bench::Menu, hadron_client::bench::Loader)>,
    /// Les touches DS tenues en ce moment d'après le clavier.
    keys: Buttons,
    /// La touche du stylet (T) enfoncée.
    touch_key: bool,
    /// Les manettes du PC (`None` si gilrs n'a pas pu démarrer).
    gamepads: Option<Gilrs>,
    gpu: Option<Gpu>,
    error: Option<anyhow::Error>,
}

impl App {
    /// Les touches DS tenues maintenant, et le stylet : clavier **et** toutes les manettes
    /// branchées.
    fn held(&mut self) -> (Buttons, bool) {
        let mut held = self.keys;
        let mut touching = self.touch_key;
        if let Some(gilrs) = &mut self.gamepads {
            // gilrs tient l'état de chaque bouton à jour en lisant ses événements : on les
            // vide tous (on ne s'en sert pas un par un), puis on lit l'état.
            while gilrs.next_event().is_some() {}
            for (_, pad) in gilrs.gamepads() {
                held = held | gamepad_buttons(&pad);
                touching |= gamepad_touching(&pad);
            }
        }
        (held, touching)
    }
}

/// Ce que montre le titre : nos PV, les siens, la phase du combat, et la jauge de la Fusion
/// pure (état, valeur, compteur d'après-fusion).
type Shown = (i32, i32, Phase, Option<(SoulState, i32, i32)>);

/// Tout ce qui sert à peindre, et le combat qu'on filme.
struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    /// La scène du rastériseur logiciel (ADR-0012) et l'image qu'il a faite au dernier pas.
    software: Option<Box<SoftwareScene>>,
    soft_image: Option<Vec<u8>>,
    /// L'écran du bas de ce pas (notre moteur 2D, EXP-040).
    soft_bottom: Option<Vec<u8>>,
    /// La première image DS du pas (écrans du haut et du bas) : sa 3D avec la 2D du pas
    /// d'avant ([`SoftwareScene::two_screens`], EXP-051) ; `soft_image` et `soft_bottom` sont
    /// la seconde. `None` : la même image pendant tout le pas (fin du combat).
    soft_first: Option<(Vec<u8>, Vec<u8>)>,
    /// Notre combat tel que le pas d'avant l'a laissé : sa 2D est celle de la première image
    /// du pas suivant.
    before: Option<Box<Training>>,
    /// La scène de fin du combat (EXP-041), jouée après le verdict.
    ending: Option<Box<Ending>>,
    /// La ROM, où la scène de fin relit ses textures si la saleté a changé (EXP-066).
    rom: Arc<Rom>,
    /// Les touches tenues au tour d'avant de la fin : une touche n'est « nouvelle » que si
    /// elle ne l'était pas (panneau « TRY AGAIN? »).
    ending_held: Buttons,
    /// La mise en page des deux écrans (F4).
    layout: Layout,
    /// Notre Robo et l'adversaire, avec l'animation que chacun joue.
    actors: (Actor, Actor),
    /// L'arène de test simulée, et les réglages de notre Robo (pour recommencer un film).
    training: Training,
    params: OurParams,
    terrain: Arc<Terrain>,
    /// Ce qui bouge dans l'arène, au départ (EXP-036, palier 3).
    motion: hadron_sim::arena::ArenaMotion,
    poser: Arc<Poser>,
    /// Le film rejoué, s'il y en a un.
    film: Option<FilmPlayer>,
    /// Le lancement en cours (jusqu'au coup d'envoi), et de quoi en recommencer un.
    launch: Option<Launch>,
    /// La phase du lancement que montre le titre.
    shown_launch: Option<hadron_sim::kickoff::Phase>,
    launch_data: Option<Arc<LaunchData>>,
    /// L'ouverture d'une arène sans lancement (esprit de l'adversaire neuf, intro), pour chaque
    /// combat.
    opening: Option<hadron_client::setup::Opening>,
    /// Le son du combat (EXP-057, palier 5) : en cours, et neuf (pour recommencer) ; la
    /// sortie son ; les demandes du pas et les points pas encore livrés.
    sound: Option<BattleSound>,
    fresh_sound: Option<BattleSound>,
    speaker: Option<Speaker>,
    requests: Vec<SoundRequest>,
    points: Vec<[i16; 2]>,
    /// Le métronome des pas, et l'heure de l'image précédente.
    clock: StepClock,
    last_frame: Instant,
    /// Ce que montre le titre de la fenêtre : nos PV, les siens, la phase du combat
    /// (provisoire, en attendant le HUD du palier 4 : choix du développeur).
    shown_hp: Option<Shown>,
    /// Le banc d'essai (F2), seulement avec la feature `bench` (ADR-0011).
    #[cfg(feature = "bench")]
    bench: hadron_client::bench::Bench,
}

/// Un film en cours de lecture : le prochain pas à jouer, et lecture ou pause.
struct FilmPlayer {
    film: Film,
    next: usize,
    playing: bool,
    /// Où écrire le signal de départ pour BizHawk (`--sync`).
    sync: Option<PathBuf>,
}

impl FilmPlayer {
    /// Signale un départ à BizHawk : un numéro nouveau à chaque fois (l'heure, en
    /// millisecondes). Une erreur d'écriture est seulement affichée : le film continue.
    fn signal_start(&self) {
        let Some(path) = &self.sync else { return };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        if let Err(error) = std::fs::write(path, format!("{now}\n")) {
            eprintln!("{} : signal non écrit ({error})", path.display());
        }
    }
}

/// La taille de la fenêtre à son ouverture, en pixels physiques : les deux écrans de la mise en
/// page de départ, agrandis du plus grand facteur entier qui tient sur l'écran principal
/// (`screen::opening_scale`) ; sans écran connu, × 2.
fn opening_size(event_loop: &ActiveEventLoop, view: View) -> winit::dpi::PhysicalSize<u32> {
    use hadron_client::screen::opening_scale;
    let scale = event_loop
        .primary_monitor()
        .or_else(|| event_loop.available_monitors().next())
        .map_or(2, |monitor| {
            let size = monitor.size();
            opening_scale([size.width, size.height], view)
        });
    let (w, h) = view.size();
    winit::dpi::PhysicalSize::new(w * scale, h * scale)
}

/// Place la fenêtre au milieu de l'écran où elle s'ouvre (taille extérieure : bordures et barre
/// de titre comprises ; en pixels physiques, comme l'écran). Sans écran connu : on la laisse.
fn center_on_screen(window: &Window) {
    let Some(monitor) = window.current_monitor() else {
        return;
    };
    let (screen, origin, size) = (monitor.size(), monitor.position(), window.outer_size());
    // `i64` : la différence peut être négative si la fenêtre est plus grande que l'écran.
    let middle = |start: i32, screen: u32, size: u32| {
        (i64::from(start) + (i64::from(screen) - i64::from(size)) / 2) as i32
    };
    window.set_outer_position(winit::dpi::PhysicalPosition::new(
        middle(origin.x, screen.width, size.width),
        middle(origin.y, screen.height, size.height),
    ));
}

impl Gpu {
    /// La fenêtre, la carte graphique, et le combat `fight` (rejouant `film` s'il y en a
    /// un). `menu` : le formulaire du banc d'essai (paramètre présent avec la feature
    /// seulement : `#[cfg]` marche aussi sur un paramètre).
    fn new(
        event_loop: &ActiveEventLoop,
        rom: Arc<Rom>,
        fight: Fight,
        film: Option<FilmPlayer>,
        #[cfg(feature = "bench")] (menu, loader): (
            hadron_client::bench::Menu,
            hadron_client::bench::Loader,
        ),
    ) -> anyhow::Result<Self> {
        // On défait la fiche en ses quatre morceaux (comme un `auto [a, b] = …` du C++).
        let Fight {
            actors,
            arena,
            params,
            launch_data,
            opening,
            software,
            ending,
            sound,
        } = fight;
        // Créée invisible, centrée sur l'écran, puis montrée : elle n'apparaît jamais ailleurs.
        let attributes = Window::default_attributes()
            .with_title("Hadron")
            .with_inner_size(opening_size(event_loop, Layout::default().into()))
            .with_window_icon(hadron_client::screen::window_icon())
            .with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes)?);
        center_on_screen(&window);
        window.set_visible(true);

        // Comme dans le prototype : instance → surface → adaptateur → carte et file.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .context("aucune carte graphique compatible")?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("surface non prise en charge par cette carte")?;
        surface.configure(&device, &config);
        // Le banc d'essai peint dans la même image que nous : même format de pixels.
        #[cfg(feature = "bench")]
        let bench = hadron_client::bench::Bench::new(&window, &device, config.format, menu, loader);

        let renderer = Renderer::new(&device, config.format, &arena);
        let mut training = film
            .as_ref()
            .map_or_else(|| params.duel(), |p| film_training(&p.film, &params))
            .with_terrain(arena.terrain.clone())
            .with_arena(arena.motion.clone())
            .with_poser(arena.poser.clone());
        let launch = launch_data
            .as_ref()
            .map(|data| Launch::start(data.clone(), &mut training));
        // Sans lancement, l'ouverture et l'esprit de l'adversaire de l'affiche (avec,
        // `Launch::start` a créé l'esprit).
        if let (None, Some(opening)) = (&launch, &opening) {
            opening.apply(&mut training);
        }
        Ok(Self {
            rom,
            software,
            soft_image: None,
            soft_bottom: None,
            soft_first: None,
            before: None,
            ending,
            ending_held: Buttons::NONE,
            layout: Layout::default(),
            window,
            surface,
            config,
            device,
            queue,
            renderer,
            actors,
            training,
            launch,
            shown_launch: None,
            launch_data,
            opening,
            sound: sound.clone(),
            fresh_sound: sound,
            // Sans carte son, le combat continue, muet.
            speaker: Speaker::open(None)
                .inspect_err(|error| eprintln!("sortie son indisponible ({error:#})"))
                .ok(),
            requests: Vec::new(),
            points: Vec::new(),
            params,
            terrain: arena.terrain.clone(),
            motion: arena.motion.clone(),
            poser: arena.poser.clone(),
            film,
            clock: StepClock::new(),
            last_frame: Instant::now(),
            shown_hp: None,
            #[cfg(feature = "bench")]
            bench,
        })
    }

    /// Fait les pas de combat dus depuis l'image précédente. Chaque tour imite celui du jeu :
    /// le pas, puis la lecture de la manette (`held`), qui servira au pas suivant. En film,
    /// les lectures viennent du relevé, et l'adversaire bouge comme dans le jeu.
    fn simulate(&mut self, held: Buttons, touching: bool) {
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        self.last_frame = now;
        // Banc d'essai ouvert : le combat attend, et le temps passé n'est pas rattrapé à la
        // fermeture (on ne donne pas ce temps au métronome).
        if self.bench_open() {
            return;
        }
        let steps = self.clock.advance(elapsed);
        for _ in 0..steps {
            let enemy_before = self.training.target;
            match &mut self.film {
                Some(player) if !player.playing => continue,
                // Un tour par créneau, comme le jeu : pendant le ralenti du KO, un tour sur
                // deux n'avance pas dans le film (EXP-023).
                Some(player) => {
                    if player.next == player.film.steps.len() {
                        // Après le dernier pas : les tours sans pas qui restent (verdict).
                        if self.training.bout.turn() == hadron_sim::bout::Turn::KoDisplay {
                            self.training.tick();
                        } else {
                            player.playing = false;
                            eprintln!("fin du film (Entrée = recommencer)");
                        }
                    } else if player.film.play_tick(player.next, &mut self.training) {
                        player.next += 1;
                    }
                }
                None => match &mut self.launch {
                    // Le lancement, jusqu'au coup d'envoi.
                    Some(launch) => launch.tick(&mut self.training),
                    None => {
                        self.training.tick();
                    }
                },
            }
            // Les marionnettes suivent : notre Robo selon son état et son regard,
            // l'adversaire selon ses déplacements (immobile hors film : en garde) ; pendant le
            // lancement, la pose du dé ouvert.
            match &self.launch {
                Some(launch) => {
                    hadron_client::launch::puppets(launch, &mut self.actors, &self.training)
                }
                None => puppets_step(&mut self.actors, &self.training, enemy_before),
            }
            // Les sons du pas (EXP-057, palier 5) : le lancement, puis le combat ; la fin
            // ajoute les siens ci-dessous.
            if let Some(launch) = &self.launch {
                self.requests.extend_from_slice(&launch.kickoff.sounds);
            }
            self.requests.extend_from_slice(&self.training.sounds);
            if self.launch.as_ref().is_some_and(Launch::done) {
                self.launch = None;
            }
            match self.ending_frame(held) {
                Some((top, bottom)) => {
                    self.soft_image = Some(top);
                    self.soft_bottom = Some(bottom);
                    self.soft_first = None;
                }
                None => match self.software_screens() {
                    Some([first, (top, bottom)]) => {
                        self.soft_first = Some(first);
                        self.soft_image = Some(top);
                        // Sans moteur 2D du bas : pas d'écran du bas (image vide).
                        self.soft_bottom = (!bottom.is_empty()).then_some(bottom);
                    }
                    None => {
                        self.soft_first = None;
                        self.soft_image = None;
                        self.soft_bottom = None;
                    }
                },
            }
            self.play_turn();
            self.before = Some(Box::new(self.training.clone()));
            if self.film.is_none() {
                self.training.read_input(held, touching);
            }
        }
        // Les points des pas faits à cette image partent ensemble vers la carte son.
        if let Some(speaker) = &mut self.speaker {
            speaker.play(&self.points);
        }
        self.points.clear();
    }

    /// Le son du pas : les demandes réunies passent par la couche du jeu, puis par l'horloge du
    /// son, qui rend les points du tour. Une erreur coupe le son, pas le combat.
    fn play_turn(&mut self) {
        if let Some(sound) = &mut self.sound
            && let Err(error) = sound.turn(&self.requests, &mut self.points)
        {
            eprintln!("son arrêté : {error:#}");
            self.sound = None;
        }
        self.requests.clear();
    }

    /// Les deux images du rastériseur logiciel pour ce pas ([`SoftwareScene::two_screens`]),
    /// : le combat, le lancement depuis le cube (dés et canon provisoires,
    /// EXP-042) et la scène de la Fusion pure (EXP-051).
    fn software_screens(&mut self) -> Option<[(Vec<u8>, Vec<u8>); 2]> {
        let software = self.software.as_mut()?;
        let before = self.before.as_deref().unwrap_or(&self.training);
        Some(software.two_screens(before, &self.training, self.launch.as_ref()))
    }

    /// Après le verdict, hors film : la fin du combat (EXP-041), un
    /// pas de combat = deux images de la fin. Au tour du verdict, elle commence (écran blanc) ;
    /// ensuite, elle avance. Rend les deux écrans, ou `None` (pas de fin à montrer).
    fn ending_frame(&mut self, held: Buttons) -> Option<(Vec<u8>, Vec<u8>)> {
        if self.film.is_some() {
            return None;
        }
        let Phase::Over(verdict) = self.training.bout.phase else {
            return None;
        };
        // Le combat jugé, lu avant d'emprunter le générateur (`&mut self.training.rand`).
        let fight = self.training.fight_record();
        let ending = self.ending.as_mut()?;
        // Le panneau « TRY AGAIN? » : la croix gauche ou droite bascule le choix, A le valide
        // (son effet : Phase 11 ; Entrée relance le combat).
        let fresh = |b: Buttons| held.contains(b) && !self.ending_held.contains(b);
        ending.press(
            fresh(Buttons::LEFT) || fresh(Buttons::RIGHT),
            fresh(Buttons::A),
        );
        self.ending_held = held;
        if ending.running() {
            let sounds = ending.advance(FRAMES_PER_STEP as u32);
            self.requests.extend(sounds);
        } else {
            // La saleté de la fin du combat : celle que la scène de fin montre (EXP-066).
            if let Some(dirt) = self.training.fusion.as_ref().and_then(|f| f.dirt.as_ref())
                && let Err(error) = ending.set_dirt(&self.rom, &DirtLevels::of_dirt(dirt))
            {
                eprintln!("saleté de la scène de fin non reprise ({error:#})");
            }
            if !ending.start(verdict, &mut self.training.rand, fight) {
                return None;
            }
        }
        Some(ending.screens())
    }

    /// Le banc d'essai est-il ouvert ? Toujours non sans la feature `bench`.
    fn bench_open(&self) -> bool {
        #[cfg(feature = "bench")]
        return self.bench.open;
        #[cfg(not(feature = "bench"))]
        return false;
    }

    /// Les PV des deux Robos dans le titre de la fenêtre, quand ils changent, puis le verdict.
    fn show_hp(&mut self) {
        // Pendant le lancement : la phase, et les touches qui y servent.
        if let Some(launch) = &self.launch {
            use hadron_sim::kickoff::Phase as Launching;
            let phase = launch.kickoff.phase;
            if self.shown_launch != Some(phase) {
                self.shown_launch = Some(phase);
                self.shown_hp = None;
                let hint = match phase {
                    Launching::Intro => "intro (Espace = passer)",
                    Launching::Cannon => {
                        "canon : croix = viser, Espace dans les derniers instants = puissance"
                    }
                    Launching::Dice | Launching::Opening => "dés : martèle Espace pour sortir",
                    Launching::Fight => "combat !",
                };
                self.window
                    .set_title(&format!("Hadron : lancement, {hint}"));
            }
            return;
        }
        self.shown_launch = None;
        let t = &self.training;
        let soul = t.fusion.map(|f| (f.soul.state, f.soul.gauge, f.soul.after));
        let now = (t.health.hp, t.foe_hp(), t.bout.phase, soul);
        if self.shown_hp == Some(now) {
            return;
        }
        self.shown_hp = Some(now);
        let (ours, theirs, phase, soul) = now;
        let end = match phase {
            Phase::Fight => "",
            Phase::Scene { .. } => " : Fusion pure !",
            Phase::Ko { .. } => " : KO !",
            Phase::TimeUp { .. } => " : temps écoulé !",
            Phase::Over(Verdict::Win) => " : victoire ! (Entrée = rejouer)",
            Phase::Over(Verdict::Loss) => " : défaite… (Entrée = rejouer)",
            Phase::Over(Verdict::Draw) => " : égalité (Entrée = rejouer)",
            Phase::Pause => " : pause",
            Phase::Leaving { .. } => " : combat quitté",
            Phase::Left { .. } => " : combat quitté (Entrée = rejouer)",
        };
        // La jauge, en attendant un HUD (Phase 9).
        let fusion = match soul {
            Some((SoulState::Idle, gauge, 0)) if gauge > 0 => {
                format!(" | Fusion {gauge} (T / Y)")
            }
            Some((SoulState::Idle, _, after)) if after > 0 => format!(" | boue ({after})"),
            Some((SoulState::Boosted, gauge, _)) => format!(" | FUSION {gauge}"),
            _ => String::new(),
        };
        self.window.set_title(&format!(
            "Hadron : PV {ours} (nous) contre {theirs} (adversaire){end}{fusion}"
        ));
    }

    /// En jeu libre, une fois le combat fini ou quitté par le menu de pause, Entrée en relance
    /// un (avant, Entrée reste la touche Start de la manette). Rend `true` si la touche a servi.
    fn restart_key(&mut self, code: KeyCode) -> bool {
        // décision : ce combat libre est lancé hors de `--game` ; quitté (Quit puis Yes, ou Start à
        // l'entraînement), il reste au noir et Entrée le relance. Dans `--game`, le jeu ramène à la
        // carte ou au Garage (EXP-064).
        let over = matches!(
            self.training.bout.phase,
            Phase::Over(_) | Phase::Left { .. }
        );
        if self.film.is_some() || code != KeyCode::Enter || !over {
            return false;
        }
        self.restart();
        true
    }

    /// Un combat libre neuf, avec les réglages et l'arène en place : l'arbitre au départ, le
    /// lancement s'il y en a un, les marionnettes à zéro.
    fn restart(&mut self) {
        self.training = self
            .params
            .duel()
            .with_terrain(self.terrain.clone())
            .with_arena(self.motion.clone())
            .with_poser(self.poser.clone());
        self.launch = self
            .launch_data
            .as_ref()
            .map(|data| Launch::start(data.clone(), &mut self.training));
        if let (None, Some(opening)) = (&self.launch, &self.opening) {
            opening.apply(&mut self.training);
        }
        self.actors.0.reset();
        self.actors.1.reset();
        self.sound = self.fresh_sound.clone();
        if let Some(ending) = &mut self.ending {
            ending.stop();
        }
        if let Some(software) = &mut self.software {
            software.rewind_hud();
        }
    }

    /// Remplace le combat par `fight` (« Lancer » du banc d'essai) : nouveaux Robos et
    /// nouvelle arène sur la carte graphique, puis un combat libre (un film en cours est
    /// abandonné).
    #[cfg(feature = "bench")]
    fn relaunch(&mut self, fight: Fight) {
        let Fight {
            actors,
            arena,
            params,
            launch_data,
            opening,
            software,
            ending,
            sound,
        } = fight;
        // Le peintre garde sur la carte les modèles et les textures des Robos et de l'arène :
        // on en fait un neuf (l'ancien est libéré en sortant, par `Drop`). La vue des
        // collisions (F1) reste comme elle était.
        let show_collisions = self.renderer.show_collisions;
        self.renderer = Renderer::new(&self.device, self.config.format, &arena);
        self.renderer.show_collisions = show_collisions;
        self.actors = actors;
        self.params = params;
        self.terrain = arena.terrain;
        self.motion = arena.motion;
        self.poser = arena.poser;
        self.launch_data = launch_data;
        self.opening = opening;
        self.fresh_sound = sound;
        self.software = software;
        self.ending = ending;
        self.soft_image = None;
        self.soft_bottom = None;
        self.soft_first = None;
        self.before = None;
        self.film = None;
        self.shown_hp = None;
        self.shown_launch = None;
        // Le chargement a pris du temps : sans cela, le métronome le rattraperait d'un coup
        // (des dizaines de pas à la première image).
        self.clock = StepClock::new();
        self.last_frame = Instant::now();
        self.restart();
    }

    /// Les touches du mode film : Espace = lecture / pause, Entrée = recommencer. Rend
    /// `true` si la touche a servi au film.
    fn film_key(&mut self, code: KeyCode) -> bool {
        let Some(player) = &mut self.film else {
            return false;
        };
        match code {
            // Pause au milieu du film : le client seul (BizHawk continue).
            KeyCode::Space if player.next > 0 && player.next < player.film.steps.len() => {
                player.playing = !player.playing;
            }
            // Départ (Espace au début ou à la fin, Entrée n'importe quand) : du début, avec
            // le signal pour BizHawk.
            KeyCode::Space | KeyCode::Enter => {
                self.training = film_training(&player.film, &self.params)
                    .with_terrain(self.terrain.clone())
                    .with_arena(self.motion.clone())
                    .with_poser(self.poser.clone());
                self.actors.0.reset();
                self.actors.1.reset();
                self.sound = self.fresh_sound.clone();
                player.next = 0;
                player.playing = true;
                player.signal_start();
            }
            _ => return false,
        }
        true
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Peint une image dans la fenêtre.
    fn render(&mut self) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.surface.configure(&self.device, &self.config);
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        // La première image DS du pas montre sa 3D avec la 2D du pas d'avant ; la seconde,
        // avec la sienne (EXP-051).
        let (top, bottom) = match &self.soft_first {
            Some((top, bottom)) if !self.clock.second_frame() => (
                Some(top.as_slice()),
                (!bottom.is_empty()).then_some(bottom.as_slice()),
            ),
            _ => (self.soft_image.as_deref(), self.soft_bottom.as_deref()),
        };
        self.renderer.render(
            &self.queue,
            &mut encoder,
            &self.training,
            top,
            bottom,
            self.layout,
            &view,
            self.config.width,
            self.config.height,
        );
        // Le banc d'essai par-dessus l'image du jeu (rien s'il est fermé).
        #[cfg(feature = "bench")]
        self.bench.paint(
            &self.window,
            &self.device,
            &self.queue,
            &mut encoder,
            &view,
            [self.config.width, self.config.height],
        );
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Une seule fois : ensuite, le combat est confié à la partie graphique.
        let Some(fight) = self.fight.take() else {
            return;
        };
        #[cfg(feature = "bench")]
        let gpu = Gpu::new(
            event_loop,
            Arc::clone(&self.rom),
            fight,
            self.film.take(),
            self.bench
                .take()
                .expect("formulaire du banc, pris une seule fois"),
        );
        #[cfg(not(feature = "bench"))]
        let gpu = Gpu::new(event_loop, Arc::clone(&self.rom), fight, self.film.take());
        match gpu {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(gpu) = &mut self.gpu else { return };
        #[cfg(feature = "bench")]
        {
            // F2 (à l'appui, sans la répétition du clavier) : ouvrir ou fermer le banc
            // d'essai. On lâche toutes les touches du combat : une touche tenue à
            // l'ouverture ne doit pas rester enfoncée pour l'arbitre.
            if let WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::F2),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } = event
            {
                gpu.bench.open = !gpu.bench.open;
                self.keys = Buttons::NONE;
                self.touch_key = false;
                return;
            }
            // Menu ouvert : egui voit l'événement le premier ; s'il le garde, c'est fini.
            if gpu.bench.on_event(&gpu.window, &event) {
                return;
            }
            // Menu ouvert : le clavier ne va plus au combat (Échap ferme toujours).
            let escape = matches!(
                &event,
                WindowEvent::KeyboardInput {
                    event: KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        ..
                    },
                    ..
                }
            );
            if gpu.bench.open && matches!(event, WindowEvent::KeyboardInput { .. }) && !escape {
                return;
            }
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => gpu.resize(size.width, size.height),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => event_loop.exit(),
            // Les autres touches : on tient à jour la manette (enfoncée ou relâchée).
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        ..
                    },
                ..
            } => {
                // F1 : montrer ou cacher le plan des collisions (vue de débogage).
                if state == ElementState::Pressed && code == KeyCode::F1 {
                    gpu.renderer.show_collisions = !gpu.renderer.show_collisions;
                    return;
                }
                // F4 : la mise en page suivante des deux écrans (choix du développeur).
                if state == ElementState::Pressed && code == KeyCode::F4 {
                    gpu.layout = gpu.layout.next();
                    eprintln!("écrans : {:?}", gpu.layout);
                    return;
                }
                // En film, Espace et Entrée pilotent la lecture (à l'appui seulement).
                if state == ElementState::Pressed && gpu.film_key(code) {
                    return;
                }
                // En jeu libre, Entrée relance un combat.
                if state == ElementState::Pressed && gpu.restart_key(code) {
                    return;
                }
                if code == TOUCH_KEY {
                    self.touch_key = state == ElementState::Pressed;
                }
                if let Some(button) = keyboard_button(code) {
                    self.keys = match state {
                        ElementState::Pressed => self.keys | button,
                        ElementState::Released => self.keys & !button,
                    };
                }
            }
            WindowEvent::RedrawRequested => {
                hadron_raster::frame!();
                let (held, touching) = self.held();
                let Some(gpu) = &mut self.gpu else { return };
                gpu.simulate(held, touching);
                gpu.show_hp();
                // Le banc : les aperçus et le combat que son commis a préparés (sans jamais
                // attendre). Un combat arrivé prend la place de l'ancien ; il a été lu dans la
                // ROM par la même recette qu'au démarrage.
                #[cfg(feature = "bench")]
                if let Some(fight) = gpu.bench.update(&gpu.device, &gpu.queue) {
                    gpu.relaunch(fight);
                }
                gpu.render();
                // Redemander une image aussitôt : on redessine en continu.
                gpu.window.request_redraw();
            }
            _ => {}
        }
    }
}

/// Lit la sauvegarde `path` comme le jeu au démarrage (EXP-066) : sans fichier, une cartouche
/// neuve ; sans partie, une partie neuve ([`hadron_assets::complete_save`]).
/// Un fichier local du dépôt, pris par défaut. La version finale (sans le banc) le cherche depuis
/// le dossier courant : elle ne doit porter aucun chemin du PC qui l'a compilée.
fn repo_file(name: &str) -> PathBuf {
    #[cfg(feature = "bench")]
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    #[cfg(not(feature = "bench"))]
    let root = ".";
    PathBuf::from(root).join(name)
}

fn read_save_file(rom: &Rom, path: &std::path::Path) -> anyhow::Result<hadron_formats::Save> {
    let save = match std::fs::read(path) {
        Ok(bytes) => hadron_formats::read_save(&bytes)
            .with_context(|| format!("{} : sauvegarde illisible", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("{} absente : partie neuve.", path.display());
            hadron_formats::Save {
                system: None,
                game: None,
                records: None,
                broken: false,
            }
        }
        Err(error) => return Err(error).with_context(|| format!("{}", path.display())),
    };
    // (`--game` le montre aussi : l'écran d'erreur, puis l'effacement imposé.)
    if save.broken {
        eprintln!("{} abîmée : le jeu remet tout à neuf.", path.display());
    }
    hadron_assets::complete_save(rom, save).context("partie neuve")
}

/// La langue choisie (13.4, EXP-076) : les fichiers traduits de la ROM Europe posés sur la ROM
/// USA `rom` (lue dans `usa`). Note dans `settings` si la ROM Europe est là (le menu n'offre
/// les traductions qu'avec elle). Sans elle, ou si ce n'est pas la bonne : l'anglais, avec un
/// message. Aussi les dessins de la carte pris à l'Europe (`europe_chibis`).
fn use_language(
    rom: &mut Rom,
    usa: &Path,
    settings: &mut hadron_client::enhancements::Enhancements,
) {
    let path = settings.europe_path(usa);
    settings.europe = path.is_file().then(|| path.clone());
    let suffix = settings.language.suffix();
    let chibis = settings.europe_chibis();
    if suffix.is_none() && chibis.is_empty() {
        return;
    }
    let europe = std::fs::read(&path)
        .map_err(anyhow::Error::from)
        .and_then(|bytes| Ok(Rom::from_bytes(bytes)?));
    let europe = match europe {
        // `ACLP` : Custom Robo Arena, version Europe (EXP-076).
        Ok(europe) if europe.header().game_code == "ACLP" => europe,
        Ok(other) => {
            let code = &other.header().game_code;
            eprintln!(
                "{} : code de jeu {code}, pas ACLP (la ROM Europe) ; anglais.",
                path.display()
            );
            settings.europe = None;
            return;
        }
        Err(error) => {
            eprintln!(
                "{} : ROM Europe illisible ({error}) ; anglais.",
                path.display()
            );
            return;
        }
    };
    for name in chibis {
        hadron_assets::use_europe_chibi(rom, &europe, name);
    }
    let Some(suffix) = suffix else {
        return;
    };
    match hadron_assets::use_europe_language(rom, &europe, suffix) {
        Ok(count) => eprintln!(
            "langue : {} ({count} fichiers de la ROM Europe)",
            settings.language.name()
        ),
        Err(error) => eprintln!(
            "langue {} impossible ({error}) ; anglais.",
            settings.language.name()
        ),
    }
}
