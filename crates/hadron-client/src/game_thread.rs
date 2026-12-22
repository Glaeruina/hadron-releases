//! Le jeu sur son propre fil d'exécution (Phase 13, étape 13.5, point A).
//!
//! Image : deux cuisiniers. Le premier (ce fil) prépare les tours du jeu à la cadence de la
//! console ; le second (la fenêtre) ne fait que servir : il montre les images, les glisse entre
//! deux tours, et ne s'arrête jamais pour cuisiner. Un tour de combat coûte plusieurs
//! millisecondes ; sur le fil de la fenêtre, il faisait sauter des images intermédiaires à 120
//! images par seconde et plus.
//!
//! Le partage :
//! - la fenêtre publie à chaque image ses touches et ses réglages ([`Input`]) ; le jeu lit la
//!   dernière version à chaque tour, comme la console lit ses touches ;
//! - le jeu envoie après chaque tour un colis ([`Tour`]) : les écrans de ses images DS, ceux de
//!   la carte glissés pour les images intermédiaires, le son, la vibration, et ce que la fenêtre
//!   doit savoir (la carte libre, une scène au stylet, la fin) ;
//! - le menu des réglages vit dans la fenêtre : il met le jeu en pause ([`Input::paused`]), et
//!   ses sons passent par le moteur du son du jeu ([`ToGame::MenuSounds`]).
//!
//! Le jeu lui-même ne change pas : mêmes tours, à la même cadence (ADR-0009), avec les mêmes
//! touches ; seules la fenêtre et le jeu ne s'attendent plus.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hadron_client::adventure_flow::{Adventure, Step};
use hadron_client::enhancements::Enhancements;
use hadron_client::garage_scene::Shots;
use hadron_client::rumble::{Pattern, Rumble};
use hadron_sim::cadence::{CYCLES_PER_FRAME, DS_CLOCK_HZ, FRAMES_PER_STEP};
use hadron_sim::sound::SoundRequest;

/// Les images DS par seconde (≈ 59,83).
pub const FPS: f64 = DS_CLOCK_HZ as f64 / CYCLES_PER_FRAME as f64;

/// Ce que la fenêtre publie à chaque image.
#[derive(Clone, Debug)]
pub struct Input {
    /// Les touches DS tenues, déjà privées de celles que la fenêtre cache au jeu.
    pub held: u16,
    /// Le stylet posé, et où (pixels de l'écran du bas).
    pub touching: bool,
    pub touch_at: (i32, i32),
    /// Le Garage à la souris (13.6) : ce qu'elle a désigné en dernier, et les crans de la molette
    /// vers le bas depuis le début. Le numéro et le compte ne font qu'avancer : le jeu prend
    /// chaque clic et chaque cran une seule fois, quel que soit le nombre d'images entre deux
    /// tours.
    pub pick: (u32, Option<hadron_sim::garage::Pick>),
    pub wheel: i32,
    /// La souris sur l'écran du haut (pixels DS de l'image au large), et le compte des clics
    /// gauches depuis le début (la carte du monde, Phase 13).
    pub pointer: Option<(f32, f32)>,
    pub clicks: u32,
    pub settings: Enhancements,
    /// Le menu des réglages est ouvert : le jeu attend.
    pub paused: bool,
    /// L'accélération (`settings.fast_forward` images DS par image réelle, le son coupé).
    pub fast: bool,
}

/// Ce que le jeu a déjà pris de la souris ([`Input::pick`], [`Input::wheel`]).
#[derive(Default)]
struct MouseSeen {
    pick: u32,
    wheel: i32,
}

impl MouseSeen {
    /// Ce que la souris désigne de neuf pour un tour : un clic d'abord, sinon la molette (trois
    /// crans au plus ; le reste d'un grand coup est oublié).
    fn next(&mut self, input: &Input) -> Option<hadron_sim::garage::Pick> {
        let (serial, pick) = input.pick;
        if serial != self.pick {
            self.pick = serial;
            return pick;
        }
        let by = input.wheel - self.wheel;
        self.wheel = input.wheel;
        (by != 0).then(|| hadron_sim::garage::Pick::Step(by.clamp(-3, 3)))
    }
}

/// Ce que la fenêtre demande au jeu.
pub enum ToGame {
    /// Les sons d'un tour du menu des réglages (le jeu en pause) : un tour du moteur du son avec
    /// eux seuls ; la musique continue.
    MenuSounds(Vec<SoundRequest>),
}

/// Ce que le jeu envoie à la fenêtre.
pub enum FromGame {
    Tour(Box<Tour>),
    /// Le son d'un tour du menu des réglages.
    Sound(Vec<[i16; 2]>),
    /// Le jeu refait dans une autre langue (13.4) : sa ROM, pour les images du menu des
    /// réglages (le cadre, « SYSTEM », les aides B et A, *Quit*).
    Language(Arc<hadron_rom::Rom>),
}

/// Le colis d'un tour.
pub struct Tour {
    /// L'instant de son envoi.
    pub at: Instant,
    /// Les tours qu'il porte (plusieurs en accéléré, ou après un retard : seul le dernier se
    /// montre, le son de tous s'entend).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "lu par le juge du fil du jeu seulement")
    )]
    pub tours: u32,
    /// Les images DS du tour qui vient (1 : chaque image est un tour).
    pub frames: u16,
    /// Les écrans de sa première image DS, et des suivantes (absents d'un tour d'une image).
    pub first: Shots,
    pub rest: Option<Shots>,
    /// L'écran du haut de la carte glissé depuis le tour d'avant, à chaque moment intermédiaire
    /// demandé (vide hors de la carte, ou sans images intermédiaires).
    pub slides: Vec<(f64, Vec<u8>)>,
    /// Le son du tour (vide en accéléré).
    pub points: Vec<[i16; 2]>,
    pub rumble: Option<Pattern>,
    /// La carte, joueur libre (Start y ouvre le menu des réglages).
    pub map_free: bool,
    /// La carte du monde ouverte : son curseur remplace celui du système.
    pub world_open: bool,
    /// Une scène au stylet (l'écran du bas en grand avec `auto_swap`).
    pub stylus_scene: bool,
    /// L'écran montré est en 16:9 (le joueur peut en garder certains comme sur la DS).
    pub wide: bool,
    /// Un film au large : les deux écrans collés, sur toute la hauteur.
    pub film: bool,
    /// La feuille du HUD « un seul écran » d'un tour de combat, s'il est choisi (13.5) : la
    /// fenêtre montre alors l'écran du haut seul et la pose dessus.
    pub hud: Option<hadron_client::hud_wide::HudFrame>,
    /// Exit to Title sans écran-titre : le client se ferme.
    pub ended: bool,
    /// Une sauvegarde automatique vient d'être écrite : la fenêtre montre le cube.
    pub autosaved: bool,
}

impl Tour {
    /// Les écrans de l'image DS `first` du tour (la première, ou une suivante).
    pub fn shots(&self, first: bool) -> &Shots {
        match (&self.rest, first) {
            (Some(rest), false) => rest,
            _ => &self.first,
        }
    }

    /// Les écrans de sa dernière image DS : ceux qu'on voit juste avant le tour suivant.
    pub fn last_shots(&self) -> &Shots {
        self.shots(false)
    }
}

/// Le jeu qui tourne sur son fil ; le lâcher l'arrête (après son tour en cours, sauvegardes
/// comprises).
pub struct Game {
    input: Arc<Mutex<Input>>,
    to: Option<mpsc::Sender<ToGame>>,
    pub from: mpsc::Receiver<FromGame>,
    thread: Option<JoinHandle<()>>,
}

impl Game {
    /// Lance `flow` sur son fil, avec les touches et réglages de départ `input` ; les
    /// sauvegardes s'écrivent dans `save_path`.
    pub fn start(flow: Adventure, save_path: PathBuf, input: Input) -> Self {
        let shared = Arc::new(Mutex::new(input));
        let (to, inbox) = mpsc::channel();
        let (outbox, from) = mpsc::channel();
        let input = shared.clone();
        let thread = std::thread::Builder::new()
            .name("jeu".to_owned())
            // La pile du fil principal (`build.rs`, 8 Mio) : le fil du jeu recharge tout le jeu
            // quand la langue change (`map_app::relanguage`), ce qui dépasse en debug les 2 Mio
            // d'un fil par défaut (`STATUS_STACK_OVERFLOW`).
            .stack_size(8 << 20)
            .spawn(move || run(flow, &save_path, &input, &inbox, &outbox))
            .expect("fil du jeu");
        Self {
            input: shared,
            to: Some(to),
            from,
            thread: Some(thread),
        }
    }

    /// Publie les touches et réglages du moment.
    pub fn publish(&self, input: Input) {
        if let Ok(mut shared) = self.input.lock() {
            *shared = input;
        }
    }

    /// Le fil du jeu s'est-il arrêté (une erreur l'a fait tomber) ?
    pub fn stopped(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Envoie une demande au jeu.
    pub fn send(&self, message: ToGame) {
        if let Some(to) = &self.to {
            let _ = to.send(message);
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        // Sans expéditeur, le fil voit la file fermée et s'arrête.
        self.to = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            eprintln!("le fil du jeu s'est arrêté sur une erreur");
        }
    }
}

/// Les images du HUD « un seul écran », dans la langue de la ROM que joue `flow`.
fn load_hud_art(flow: &Adventure) -> Option<hadron_client::hud_wide::HudArt> {
    hadron_client::hud_wide::HudArt::load(flow.rom()?)
        .inspect_err(|error| eprintln!("HUD « un seul écran » indisponible ({error:#})"))
        .ok()
}

/// La boucle du fil du jeu : l'horloge des images DS (le facteur d'accélération en plus), un
/// tour toutes les `frames_per_tour` images, les demandes de la fenêtre entre deux.
fn run(
    mut flow: Adventure,
    save_path: &std::path::Path,
    input: &Mutex<Input>,
    inbox: &mpsc::Receiver<ToGame>,
    outbox: &mpsc::Sender<FromGame>,
) {
    let mut rumble = Rumble::default();
    let mut mouse = MouseSeen::default();
    // Le HUD « un seul écran » (13.5) : ses images, et ses peintres.
    let mut hud_art = load_hud_art(&flow);
    let mut painters = Painters::default();
    let (mut last, mut clock, mut done, mut wait) = (Instant::now(), 0.0f64, 0u64, 1u16);
    let read = || input.lock().ok().map(|shared| shared.clone());
    // La langue du jeu en cours (13.4) et les dessins pris à l'Europe : ceux posés au lancement.
    let mut language = read().map(|i| (i.settings.language, i.settings.europe_chibis()));
    loop {
        let Some(now_input) = read() else {
            return;
        };
        // La langue changée dans le menu : le jeu refait au premier moment qui s'y prête (la
        // carte, joueur libre ; l'écran-titre), une seule tentative par changement.
        let wanted = (
            now_input.settings.language,
            now_input.settings.europe_chibis(),
        );
        if !now_input.paused
            && language.as_ref() != Some(&wanted)
            && let Some(resume) = flow.resume_point()
        {
            language = Some(wanted.clone());
            match crate::map_app::relanguage(&flow, &resume, now_input.settings.clone()) {
                Ok(new) => {
                    flow = new;
                    // Les titres et les mots du HUD sont des images de la ROM : dans la nouvelle
                    // langue eux aussi.
                    hud_art = load_hud_art(&flow);
                    eprintln!("langue : {}", wanted.0.name());
                    if let Some(rom) = flow.rom()
                        && outbox.send(FromGame::Language(rom.clone())).is_err()
                    {
                        return;
                    }
                }
                Err(error) => eprintln!("langue non changée : {error:#}"),
            }
            // Le temps du rechargement ne compte pas comme du jeu en retard.
            last = Instant::now();
        }
        let now = Instant::now();
        clock += (now - last).as_secs_f64() * FPS;
        last = now;
        let due = (clock as u64).saturating_sub(done);
        done += due;
        // Un retard (fenêtre déplacée…) : au plus quelques images d'un coup ; accéléré, le
        // facteur en plus (pas pendant le menu des réglages).
        let factor = if now_input.fast && !now_input.paused {
            u64::from(now_input.settings.fast_forward)
        } else {
            1
        };
        // Les tours de cette rafale ; un seul colis à la fin (seul le dernier tour se montre),
        // avec le son et la vibration de tous.
        let mut batch: Option<Batch> = None;
        for _ in 0..due.min(8) * factor {
            wait -= 1;
            if wait > 0 {
                continue;
            }
            // Les touches du moment, à chaque tour (une rafale accélérée en compte plusieurs).
            let Some(tour_input) = read() else {
                return;
            };
            if tour_input.paused {
                // Le menu des réglages fait ses tours dans la fenêtre ; le jeu attend.
                wait = FRAMES_PER_STEP as u16;
                continue;
            }
            flow.garage_pick = mouse.next(&tour_input);
            let played = play_tour(&mut flow, &tour_input, save_path, &mut rumble);
            wait = flow.frames_per_tour();
            let ended = played.ended;
            match &mut batch {
                Some(b) => b.add(played),
                None => batch = Some(Batch::from(played)),
            }
            if ended {
                break;
            }
        }
        if let Some(batch) = batch
            && outbox
                .send(FromGame::Tour(Box::new(pack(
                    &flow,
                    batch,
                    hud_art.as_ref(),
                    &mut painters,
                ))))
                .is_err()
        {
            return;
        }
        // Jusqu'à la prochaine image DS (une attente précise : `sleep` prend sous Windows un
        // minuteur haute résolution ; l'attente d'une file, elle, s'arrondit souvent à 15 ms et
        // rendait les tours irréguliers), puis les demandes de la fenêtre.
        let next = ((done + 1) as f64 - clock) / FPS;
        std::thread::sleep(Duration::from_secs_f64(next.max(0.0)));
        loop {
            match inbox.try_recv() {
                Ok(ToGame::MenuSounds(requests)) => {
                    let settings =
                        read().map_or_else(|| now_input.settings.clone(), |i| i.settings);
                    let points = menu_sound(&mut flow, &settings, &requests);
                    if outbox.send(FromGame::Sound(points)).is_err() {
                        return;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
    }
}

/// Ce qu'un tour a fait, avant les écrans.
struct Played {
    points: Vec<[i16; 2]>,
    rumble: Option<Pattern>,
    ended: bool,
    autosaved: bool,
    /// La carte d'avant le tour, et les images par tour demandées (les images intermédiaires
    /// de la 2D glissent de là).
    pose: Option<hadron_client::map_scene::MapPose>,
    images: u32,
}

/// Les tours d'une rafale : le son de tous, la dernière vibration, la fin, et la carte d'avant
/// le dernier.
struct Batch(Played, u32);

impl From<Played> for Batch {
    fn from(played: Played) -> Self {
        Self(played, 1)
    }
}

impl Batch {
    fn add(&mut self, played: Played) {
        self.1 += 1;
        let b = &mut self.0;
        b.points.extend_from_slice(&played.points);
        b.rumble = played.rumble.or(b.rumble);
        b.ended |= played.ended;
        b.autosaved |= played.autosaved;
        b.pose = played.pose;
        b.images = played.images;
    }
}

/// Un tour du jeu avec les touches `input` : le tour, la vibration, les sauvegardes.
fn play_tour(
    flow: &mut Adventure,
    input: &Input,
    save_path: &std::path::Path,
    rumble: &mut Rumble,
) -> Played {
    let settings = input.settings.clone();
    flow.enhancements = settings.clone();
    flow.touching = input.touching;
    flow.touch_at = input.touch_at;
    flow.world_pointer = input.pointer;
    flow.world_clicks = input.clicks;
    // Les volumes de la musique et des effets (améliorations PC), avant le tour.
    if let Some(engine) = flow.engine.as_mut() {
        engine.set_volumes(settings.music_volume, settings.effects_volume);
        engine.set_smoothing(settings.sound_smoothing.chip());
    }
    // La carte d'avant le tour : les images intermédiaires de la 2D glissent de là.
    let images = if input.fast {
        1
    } else {
        settings.slides_per_tour()
    };
    let pose = (images > 1).then(|| flow.map_pose()).flatten();
    let frames = flow.frames_per_tour();
    flow.tour(input.held, frames);
    // La vibration (amélioration PC) : nos tirs, nos pertes de PV.
    let pattern = settings
        .rumble
        .then(|| rumble.tour(flow.our_hp(), &flow.sounds))
        .flatten();
    let points = if input.fast {
        Vec::new()
    } else {
        flow.points.clone()
    };
    if flow.saved || flow.game_saved || flow.erased {
        match crate::map_app::write_save(save_path, flow) {
            Ok(()) => eprintln!("sauvegarde : {}", save_path.display()),
            Err(error) => {
                eprintln!("sauvegarde non écrite : {error:#}");
                flow.write_failed();
            }
        }
    }
    let autosaved = crate::map_app::write_autosave(save_path, flow);
    let ended = flow.step == Step::Ended;
    if ended {
        eprintln!("Exit to Title : sans écran-titre (--no-title), fin.");
    }
    Played {
        points,
        rumble: pattern,
        ended,
        autosaved,
        pose,
        images,
    }
}

/// Les trois peintres du HUD au large : le combat, la carte, les autres écrans. Ils envoient à la
/// fenêtre ce qui change dans leur feuille, et elle n'en garde qu'une : celui qui prend la suite
/// d'un autre renvoie la sienne entière.
#[derive(Default)]
struct Painters {
    battle: hadron_client::hud_wide::HudPainter,
    map: hadron_client::map_hud::MapHudPainter,
    garage: hadron_client::garage_hud::GarageHudPainter,
    /// Le compte des colis, qui fait battre les pulsations.
    tours: u64,
    /// Le dernier qui a envoyé une feuille (1 à 3, dans l'ordre ci-dessus ; 0 : personne).
    last: u8,
}

impl Painters {
    /// La feuille de l'écran montré ; `None` sans HUD au large.
    fn frame(
        &mut self,
        flow: &Adventure,
        settings: &hadron_client::enhancements::Enhancements,
        art: &hadron_client::hud_wide::HudArt,
    ) -> Option<hadron_client::hud_wide::HudFrame> {
        self.tours += 1;
        if let Some(values) = flow.hud() {
            if self.last != 1 {
                self.battle.forget();
            }
            if let Some(frame) = self.battle.frame(settings, &values, art, self.tours) {
                self.last = 1;
                return Some(frame);
            }
        }
        // Sur la carte au large : son HUD (13.5).
        if let Some(values) = flow.map_hud() {
            if self.last != 2 {
                self.map.forget();
            }
            if let Some(frame) = self.map.frame(settings, &values, art, self.tours) {
                self.last = 2;
                return Some(frame);
            }
        }
        // Au Garage au large, et sur les autres écrans : leur HUD (13.6).
        let values = flow.garage_hud()?;
        if self.last != 3 {
            self.garage.forget();
        }
        let frame = self.garage.frame(settings, &values, art, self.tours)?;
        self.last = 3;
        Some(frame)
    }
}

/// Le colis de la rafale `batch` : les écrans du dernier tour, ceux de la carte glissés depuis
/// la carte d'avant lui ; daté de son envoi (la fenêtre glisse de là : la première image
/// intermédiaire ne passe pas pendant le calcul du tour).
fn pack(
    flow: &Adventure,
    batch: Batch,
    hud_art: Option<&hadron_client::hud_wide::HudArt>,
    painters: &mut Painters,
) -> Tour {
    let Batch(played, tours) = batch;
    let frames = flow.frames_per_tour();
    let images = played.images;
    let slides = match &played.pose {
        Some(from) => (1..images)
            .filter_map(|k| {
                let t = f64::from(k) / f64::from(images);
                flow.map_top_between(from, t as f32).map(|top| (t, top))
            })
            .collect(),
        None => Vec::new(),
    };
    let first = flow.screens_hd(true);
    let rest = (frames > 1).then(|| flow.screens_hd(false));
    // (Une image déjà élargie se montre élargie, même au tour où l'écran change.)
    let first_is_wide = first.0.0.len() > 4 * 256 * 192;
    let settings = flow.shown_enhancements();
    Tour {
        at: Instant::now(),
        tours,
        frames,
        first,
        rest,
        slides,
        points: played.points,
        rumble: played.rumble,
        map_free: flow.map_is_free(),
        world_open: flow.world.open,
        stylus_scene: flow.stylus_scene(),
        wide: flow.wide_here() || first_is_wide,
        film: flow.film_here(),
        hud: hud_art.and_then(|art| painters.frame(flow, &settings, art)),
        ended: played.ended,
        autosaved: played.autosaved,
    }
}

/// Un tour du moteur du son pendant le menu des réglages, avec ses seuls sons `requests` ; les
/// volumes et l'interpolation des réglages appliqués tout de suite (on les entend en les
/// changeant).
fn menu_sound(
    flow: &mut Adventure,
    settings: &Enhancements,
    requests: &[SoundRequest],
) -> Vec<[i16; 2]> {
    let mut points = Vec::new();
    let Some(engine) = flow.engine.as_mut() else {
        return points;
    };
    engine.set_volumes(settings.music_volume, settings.effects_volume);
    engine.set_smoothing(settings.sound_smoothing.chip());
    if let Err(error) = engine.turn_frames(requests, FRAMES_PER_STEP as u32, &mut points) {
        eprintln!("son du menu : {error:#}");
        points.clear();
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque clic et chaque cran de la molette est pris une fois, même relu par plusieurs tours,
    /// ou publié plusieurs fois entre deux tours.
    #[test]
    fn the_mouse_is_taken_once() {
        use hadron_sim::garage::Pick;
        let mut input = Input {
            held: 0,
            touching: false,
            touch_at: (128, 96),
            pick: (0, None),
            wheel: 0,
            pointer: None,
            clicks: 0,
            settings: Enhancements::default(),
            paused: false,
            fast: false,
        };
        let mut seen = MouseSeen::default();
        assert_eq!(seen.next(&input), None);
        input.pick = (1, Some(Pick::Line(4)));
        input.wheel = 2;
        assert_eq!(seen.next(&input), Some(Pick::Line(4)));
        assert_eq!(seen.next(&input), Some(Pick::Step(2)), "puis la molette");
        assert_eq!(seen.next(&input), None);
        // Le même endroit cliqué à nouveau.
        input.pick = (2, Some(Pick::Line(4)));
        assert_eq!(seen.next(&input), Some(Pick::Line(4)));
        input.wheel = -8;
        assert_eq!(seen.next(&input), Some(Pick::Step(-3)), "bornée");
        assert_eq!(seen.next(&input), None);
    }
    use hadron_client::adventure_flow::{SystemAssets, TitleAssets};
    use hadron_client::demo_scene::DemoAssets;
    use hadron_client::map_scene::MapScene;

    /// L'aventure avec l'écran-titre et les démos, de la sauvegarde relevée ; `None` sans ROM
    /// ni sauvegarde.
    fn flow() -> Option<Adventure> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some(rom) = std::fs::read(root.join("rom/cra-usa.nds"))
            .ok()
            .and_then(|bytes| hadron_rom::Rom::from_bytes(bytes).ok())
        else {
            eprintln!("ROM absente : test ignoré.");
            return None;
        };
        let Ok(bytes) = std::fs::read(root.join("traces/save/sram.bin")) else {
            eprintln!("sauvegarde relevée absente : test ignoré.");
            return None;
        };
        let save = hadron_formats::read_save(&bytes).expect("sauvegarde lisible");
        let saved = hadron_assets::read_saved_game(&rom, &save).expect("partie");
        let town = hadron_assets::load_explo_map(&rom).expect("ville du parc");
        Some(
            Adventure::new(
                MapScene::new(town, &saved),
                save.system.clone().expect("bloc système"),
                SystemAssets::load(&rom).expect("System"),
            )
            .with_game(save.game.clone().expect("partie").to_bytes())
            .with_title(TitleAssets::load(&rom).expect("écran-titre"))
            .with_demos(DemoAssets::load_all(&rom).expect("démos")),
        )
    }

    /// Le même jeu sur son fil : les logos, le titre, puis la démo de combat n° 1, sans
    /// toucher, accéléré ×8 ; chaque colis reçu de [`Game`] (une rafale de tours) a les écrans
    /// du même tour joué directement.
    #[test]
    fn the_game_thread_plays_the_same_game() {
        let (Some(mut direct), Some(threaded)) = (flow(), flow()) else {
            return;
        };
        let settings = Enhancements {
            fast_forward: 8,
            ..Enhancements::default()
        };
        let input = Input {
            held: 0,
            touching: false,
            touch_at: (128, 96),
            pick: (0, None),
            wheel: 0,
            pointer: None,
            clicks: 0,
            settings: settings.clone(),
            paused: false,
            fast: true,
        };
        let game = Game::start(threaded, std::env::temp_dir().join("hadron_jeu.sav"), input);
        let (mut checked, mut bursts) = (0, 0);
        while checked < 1200 {
            let FromGame::Tour(tour) = game.from.recv().expect("le jeu tourne") else {
                continue;
            };
            direct.enhancements = settings.clone();
            bursts += usize::from(tour.tours > 1);
            for _ in 0..tour.tours {
                direct.tour(0, direct.frames_per_tour());
                checked += 1;
            }
            assert_eq!(tour.frames, direct.frames_per_tour(), "tour {checked}");
            let screens = direct.screens_hd(true).0;
            assert!(tour.first.0 == screens, "tour {checked} : les écrans");
        }
        assert_eq!(direct.step, Step::Demo, "la démo est atteinte");
        assert!(bursts > 0, "aucune rafale de plusieurs tours (accéléré ×8)");
    }
}
