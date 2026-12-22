//! La fenêtre du launcher : l'installation (maquette I1), puis l'accueil dans le même cadre (H1),
//! choix du développeur du 2026-12-21.
//!
//! Tout ce qui dure (chercher, copier, vérifier) se fait dans un fil à part, qui envoie des
//! [`Event`] à la fenêtre : elle ne se fige jamais.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use anyhow::ensure;
use ed25519_compact::PublicKey;
use egui::{Color32, Context, Pos2, Rect, Ui, ViewportCommand, pos2, vec2};

use crate::draw::{self, Weight, font};
use crate::install::{Install, LastGame, Order, install_dir};
use crate::online::{self, Latest};
use crate::package::{self, EXTENSION, LAUNCHER, Package, Version};
use crate::roms::{self, Region};
use crate::texts::{self, Lang, Text};

#[cfg(test)]
mod tests;

/// La taille de la fenêtre, en points.
pub const SIZE: [f32; 2] = [960.0, 600.0];
/// La largeur du panneau orange, puis les bords de la zone de travail.
const SIDE: f32 = 296.0;
const LEFT: f32 = 330.0;
const RIGHT: f32 = 926.0;
const BOTTOM: f32 = 574.0;

/// Ce que le launcher sait de la machine ; les tests en donnent une fausse.
pub struct Env {
    /// Le programme lui-même.
    pub exe: PathBuf,
    /// Où chercher les ROM et les paquets.
    pub dirs: Vec<PathBuf>,
    pub install_dir: PathBuf,
    pub language: Lang,
    pub key: PublicKey,
    /// L'adresse des versions publiées ([`online::releases`]).
    pub releases: String,
    /// Relancer le launcher quand il s'est remplacé lui-même.
    pub relaunch: bool,
}

/// Où en est une des deux ROM.
#[derive(Clone, Debug, PartialEq)]
enum Rom {
    Searching,
    Checking,
    Missing,
    Wrong,
    /// Là, sans avoir été relue cette fois-ci.
    InPlace,
    Verified(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Play,
    Updates,
    Files,
    Language,
}

/// Une version proposée : un paquet déjà là, ou à télécharger.
#[derive(Clone)]
enum Offer {
    Here(Package),
    Online(Latest),
}

impl Offer {
    fn version(&self) -> &Version {
        match self {
            Offer::Here(package) => &package.label.version,
            Offer::Online(latest) => &latest.version,
        }
    }

    /// Ses nouveautés dans la langue `lang` (à défaut, en anglais).
    fn news(&self, lang: Lang) -> &[String] {
        match self {
            Offer::Here(package) => news_in(&package.label.news, lang),
            Offer::Online(latest) => news_in(&latest.news, lang),
        }
    }
}

/// Des nouveautés par code de langue.
type News = BTreeMap<String, Vec<String>>;

/// Celles de la langue `lang`, à défaut en anglais.
fn news_in(news: &News, lang: Lang) -> &[String] {
    let news = news.get(lang.code()).or_else(|| news.get("en"));
    news.map_or(&[], Vec::as_slice)
}

/// Où en est la recherche en ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Looking,
    Done,
    Unreachable,
}

/// Le temps entre deux recherches quand on revient sur la fenêtre.
const LOOK_EVERY: Duration = Duration::from_secs(3600);

/// Le travail en cours : l'anneau se remplit.
struct Busy {
    title: &'static Text,
    progress: f32,
    /// Le résultat, montré quand l'anneau est plein.
    done: Option<Done>,
}

enum Done {
    Installed(Install),
    /// Le dossier à jour, et si le launcher a changé ; ce qu'on en dit.
    Applied(Install, bool, Option<&'static Text>),
    /// La ROM Europe ajoutée.
    Added,
}

/// Ce qu'un fil de travail envoie.
enum Event {
    Rom(Region, Rom),
    SearchDone,
    /// Un paquet donné par le joueur, ou trouvé tout seul.
    Offer(anyhow::Result<Package>),
    /// L'affichette de la dernière version en ligne.
    Latest(anyhow::Result<Latest>),
    Progress(f32),
    Done(anyhow::Result<Done>),
    Stopped(bool),
}

pub struct App {
    env: Env,
    lang: Lang,
    install: Option<Install>,
    roms: [Rom; 2],
    /// Le dossier où installer, le raccourci, et le paquet à installer.
    dir: PathBuf,
    shortcut: bool,
    package: Option<Package>,
    tab: Tab,
    /// La dernière partie, et les nouveautés de la version installée.
    last: Option<LastGame>,
    news: News,
    offer: Option<Offer>,
    look: Look,
    looked: Instant,
    busy: Option<Busy>,
    playing: bool,
    /// Une bonne nouvelle, ou une erreur et son détail.
    notice: Option<(bool, String)>,
    focused: bool,
    send: Sender<Event>,
    events: Receiver<Event>,
}

impl App {
    pub fn new(ctx: &Context, env: Env) -> Self {
        ctx.set_fonts(draw::fonts());
        // Le dossier où est ce programme, sinon le dossier habituel : un installateur relancé retrouve
        // le jeu au lieu de le réinstaller par-dessus.
        let beside = env.exe.parent().and_then(Install::open);
        let install = beside.or_else(|| Install::open(&env.install_dir));
        let attached = Package::attached(&env.exe, &env.key).ok().flatten();
        let (send, events) = channel();
        let mut app = Self {
            lang: install.as_ref().map_or(env.language, |i| i.state.language),
            dir: env.install_dir.clone(),
            install,
            roms: [Rom::Searching, Rom::Searching],
            shortcut: true,
            package: None,
            tab: Tab::Play,
            last: None,
            news: News::new(),
            offer: None,
            look: Look::Looking,
            looked: Instant::now(),
            busy: None,
            playing: false,
            notice: None,
            focused: true,
            send,
            events,
            env,
        };
        if app.install.is_some() {
            app.enter_home();
            let installed = app.install.as_ref().map(|i| &i.state.version);
            let attached = attached.filter(|p| Some(&p.label.version) > installed);
            app.offer = attached.map(Offer::Here);
            app.look_for_updates(ctx);
            app.look_online(ctx);
        } else {
            // Le paquet collé à l'installateur, sinon le plus récent à côté.
            let key = &app.env.key;
            app.package = attached;
            app.package =
                (app.package.take()).or_else(|| package::newest(&app.env.dirs, None, key));
            let dirs = app.env.dirs.clone();
            app.work(ctx, move |send| {
                roms::search(&dirs, |r, path| send(Event::Rom(r, Rom::Verified(path))));
                send(Event::SearchDone);
            });
        }
        app
    }

    /// Fait `job` dans un fil à part ; chaque événement envoyé réveille la fenêtre.
    fn work(&self, ctx: &Context, job: impl FnOnce(&dyn Fn(Event)) + Send + 'static) {
        let (send, ctx) = (self.send.clone(), ctx.clone());
        std::thread::spawn(move || {
            job(&|event| {
                // (La fenêtre fermée entre-temps : plus personne n'écoute.)
                let _ = send.send(event);
                ctx.request_repaint();
            });
        });
    }

    fn t(&self, text: &Text) -> &'static str {
        text.get(self.lang)
    }

    /// Relit le dossier installé : ses ROM, sa dernière partie, ses nouveautés.
    fn enter_home(&mut self) {
        let Some(install) = &self.install else { return };
        self.roms = Region::ALL.map(|r| match install.rom(r).is_file() {
            true => Rom::InPlace,
            false => Rom::Missing,
        });
        self.last = install.last_game();
        let package = Package::read(&install.current_package(), &self.env.key);
        self.news = package.map(|p| p.label.news).unwrap_or_default();
    }

    fn look_for_updates(&self, ctx: &Context) {
        let Some(install) = &self.install else { return };
        let (dirs, key) = (self.env.dirs.clone(), self.env.key);
        // Plus neuf que le jeu, et que ce qui est déjà proposé.
        let known = self.offer.as_ref().map(Offer::version);
        let version = known.unwrap_or(&install.state.version).clone();
        self.work(ctx, move |send| {
            if let Some(package) = package::newest(&dirs, Some(&version), &key) {
                send(Event::Offer(Ok(package)));
            }
        });
    }

    /// Demande la dernière version publiée.
    fn look_online(&mut self, ctx: &Context) {
        (self.look, self.looked) = (Look::Looking, Instant::now());
        let base = self.env.releases.clone();
        self.work(ctx, move |send| send(Event::Latest(online::latest(&base))));
    }

    /// Prend la version proposée : téléchargée au besoin, vérifiée, installée.
    fn start_update(&mut self, ctx: &Context) {
        let (Some(offer), Some(install)) = (self.offer.clone(), &self.install) else {
            return;
        };
        let part = install.dir.join("versions").join("telechargement.part");
        let (base, key) = (self.env.releases.clone(), self.env.key);
        self.start_apply(ctx, &texts::UPDATING, None, move |send| match offer {
            Offer::Here(package) => Ok(package),
            Offer::Online(latest) => {
                // (Le téléchargement fait presque tout l'anneau.)
                let got = online::download(&base, &latest, &part, |p| {
                    send(Event::Progress(0.95 * p));
                })
                .and_then(|()| Package::read(&part, &key))
                .and_then(|package| {
                    // (Une ancienne version, même bien signée, ne passe pas pour la dernière.)
                    let got = &package.label.version;
                    ensure!(*got == latest.version, "version {got} reçue, inattendue");
                    Ok(package)
                });
                let _ = std::fs::remove_file(&part);
                got
            }
        });
    }

    /// Un fichier donné par le joueur (choisi, ou déposé sur la fenêtre) : une ROM ou un paquet.
    /// `region` : la carte d'où il l'a choisi.
    fn take_file(&mut self, ctx: &Context, path: PathBuf, region: Option<Region>) {
        self.notice = None;
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
        {
            let key = self.env.key;
            self.work(ctx, move |send| {
                send(Event::Offer(Package::read(&path, &key)));
            });
            return;
        }
        let shown = region.unwrap_or(Region::Usa);
        let before = std::mem::replace(&mut self.roms[shown as usize], Rom::Checking);
        self.work(ctx, move |send| match roms::identify(&path) {
            Ok(Some(found)) => {
                // Le fichier va dans la bonne carte, même donné à l'autre.
                if found != shown {
                    send(Event::Rom(shown, before));
                }
                send(Event::Rom(found, Rom::Verified(path)));
            }
            _ => send(Event::Rom(shown, Rom::Wrong)),
        });
    }

    fn start(&mut self, title: &'static Text) {
        self.notice = None;
        self.busy = Some(Busy {
            title,
            progress: 0.0,
            done: None,
        });
    }

    fn start_install(&mut self, ctx: &Context) {
        let (Rom::Verified(usa), Some(package)) = (&self.roms[0], &self.package) else {
            return;
        };
        let europe = match &self.roms[1] {
            Rom::Verified(path) => Some(path.clone()),
            _ => None,
        };
        let order = Order {
            dir: self.dir.clone(),
            usa: usa.clone(),
            europe,
            package: package.clone(),
            language: self.lang,
            shortcut: self.shortcut,
        };
        self.start(&texts::INSTALLING);
        self.work(ctx, move |send| {
            let done = Install::create(&order, |p| send(Event::Progress(p)));
            send(Event::Done(done.map(Done::Installed)));
        });
    }

    /// Passe à la version que rend `get` : mise à jour, réparation, retour en arrière.
    fn start_apply(
        &mut self,
        ctx: &Context,
        title: &'static Text,
        said: Option<&'static Text>,
        get: impl FnOnce(&dyn Fn(Event)) -> anyhow::Result<Package> + Send + 'static,
    ) {
        let Some(mut install) = self.install.clone() else {
            return;
        };
        self.start(title);
        self.work(ctx, move |send| {
            let done = get(send).and_then(|package| {
                let relaunch = install.apply(&package)?;
                Ok(Done::Applied(install, relaunch, said))
            });
            send(Event::Done(done));
        });
    }

    fn start_repair(&mut self, ctx: &Context) {
        let Some(install) = self.install.clone() else {
            return;
        };
        let key = self.env.key;
        self.start_apply(ctx, &texts::CHECKING, Some(&texts::REPAIRED), move |send| {
            for (k, region) in Region::ALL.into_iter().enumerate() {
                let path = install.rom(region);
                if path.is_file() {
                    let good = roms::identify(&path)? == Some(region);
                    let rom = if good {
                        Rom::Verified(path)
                    } else {
                        Rom::Wrong
                    };
                    send(Event::Rom(region, rom));
                }
                send(Event::Progress(0.45 * (k + 1) as f32));
            }
            Package::read(&install.current_package(), &key)
        });
    }

    /// Copie dans le dossier du jeu une ROM que le joueur vient de donner.
    fn start_add(&mut self, ctx: &Context, region: Region, from: PathBuf) {
        let Some(install) = &self.install else { return };
        let to = install.rom(region);
        self.start(&texts::INSTALLING);
        self.work(ctx, move |send| {
            let (mut done, total) = (0, roms::total_size([region]) as f32);
            let copied = roms::copy(&from, &to, region, |n| {
                done += n;
                send(Event::Progress(done as f32 / total));
            });
            send(Event::Done(copied.map(|()| Done::Added)));
        });
    }

    fn play(&mut self, ctx: &Context) {
        let Some(install) = &self.install else { return };
        self.notice = None;
        match install.play() {
            Ok(mut game) => {
                self.playing = true;
                self.work(ctx, move |send| {
                    let end = game.wait();
                    send(Event::Stopped(end.is_ok_and(|end| end.success())));
                });
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            Err(error) => self.fail(&error),
        }
    }

    fn fail(&mut self, error: &anyhow::Error) {
        let text = format!("{} {error:#}", self.t(&texts::FAILED));
        self.notice = Some((false, text));
    }

    fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
        self.notice = None;
        self.change_state(|state| state.language = lang);
    }

    fn change_state(&mut self, change: impl FnOnce(&mut crate::install::State)) {
        let Some(install) = &mut self.install else {
            return;
        };
        change(&mut install.state);
        if let Err(error) = install.save_state() {
            self.fail(&error);
        }
    }

    fn receive(&mut self, ctx: &Context, event: Event) {
        match event {
            Event::Rom(region, Rom::Verified(path)) if self.install.is_some() => {
                let there = self.install.as_ref().map(|i| i.rom(region));
                // Une ROM d'ailleurs (« Ajouter ») : à copier dans le dossier.
                if there.as_ref() != Some(&path) {
                    self.start_add(ctx, region, path.clone());
                }
                self.roms[region as usize] = Rom::Verified(path);
            }
            // Un fichier donné à la main pendant la recherche garde sa place.
            Event::Rom(region, rom) => self.roms[region as usize] = rom,
            Event::SearchDone => {
                for rom in &mut self.roms {
                    if *rom == Rom::Searching {
                        *rom = Rom::Missing;
                    }
                }
            }
            Event::Offer(Ok(package)) => {
                if let Some(install) = &self.install {
                    // Le même numéro peut porter un autre contenu : une version d'essai refaite.
                    let same = package.label.version == install.state.version
                        && std::fs::read(install.current_package())
                            .is_ok_and(|current| current == package.bytes);
                    self.offer = (!same).then_some(Offer::Here(package));
                } else {
                    self.package = Some(package);
                }
            }
            Event::Latest(Ok(latest)) => {
                self.look = Look::Done;
                let known = self.offer.as_ref().map(Offer::version);
                let known = known.or(self.install.as_ref().map(|i| &i.state.version));
                if known.is_some_and(|known| latest.version > *known) {
                    self.offer = Some(Offer::Online(latest));
                }
            }
            Event::Latest(Err(error)) => {
                eprintln!("mises à jour : {error:#}");
                self.look = Look::Unreachable;
            }
            Event::Offer(Err(error)) => {
                eprintln!("paquet : {error:#}");
                self.notice = Some((false, self.t(&texts::BAD_UPDATE).to_owned()));
            }
            Event::Progress(progress) => {
                if let Some(busy) = &mut self.busy {
                    busy.progress = progress;
                }
            }
            Event::Done(Ok(done)) => {
                if let Some(busy) = &mut self.busy {
                    busy.progress = 1.0;
                    busy.done = Some(done);
                }
            }
            Event::Done(Err(error)) => {
                self.busy = None;
                self.fail(&error);
                if self.install.is_some() {
                    self.enter_home();
                }
            }
            Event::Stopped(well) => {
                self.playing = false;
                self.last = self.install.as_ref().and_then(Install::last_game);
                if !well {
                    // La dernière ligne du journal dit pourquoi.
                    let log = self.install.as_ref().map(Install::log);
                    let log = log.and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
                    let log = String::from_utf8_lossy(&log);
                    let why = log.lines().rfind(|l| !l.trim().is_empty());
                    let text = format!("{} {}", self.t(&texts::STOPPED), why.unwrap_or(""));
                    self.notice = Some((false, text));
                }
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
    }

    /// Le travail fini et l'anneau plein : son résultat.
    fn finish(&mut self, ctx: &Context, done: Done) {
        match done {
            Done::Installed(install) => {
                self.install = Some(install);
                self.tab = Tab::Play;
                self.enter_home();
                self.look_online(ctx);
            }
            Done::Applied(install, relaunch, said) => {
                let launcher = install.dir.join(LAUNCHER);
                self.install = Some(install);
                self.offer = None;
                self.enter_home();
                self.notice = said.map(|text| (true, self.t(text).to_owned()));
                if self.roms.contains(&Rom::Wrong) {
                    self.notice = None;
                }
                if relaunch && self.env.relaunch {
                    match std::process::Command::new(launcher).spawn() {
                        Ok(_) => ctx.send_viewport_cmd(ViewportCommand::Close),
                        Err(error) => self.fail(&error.into()),
                    }
                }
            }
            Done::Added => {}
        }
    }

    // ---- Le dessin ----

    fn paint(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let window = Rect::from_min_size(Pos2::ZERO, SIZE.into());
        ui.painter().rect_filled(ui.max_rect(), 0.0, draw::NIGHT);
        let panel = Rect::from_min_max(Pos2::ZERO, pos2(SIDE, window.bottom()));
        ui.painter().rect_filled(panel, 0.0, draw::ORANGE);

        // L'anneau suit l'avancement en douceur ; le résultat attend qu'il soit plein.
        let working = self.busy.is_some();
        let grown = ctx.animate_bool_with_time(egui::Id::unique("travail"), working, 0.3);
        let goal = self.busy.as_ref().map_or(0.0, |b| b.progress);
        let filled = egui::Id::unique("anneau");
        let shown = ctx.animate_value_with_time(filled, goal, if working { 0.5 } else { 0.0 });
        let time = ui.input(|i| i.time);
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
            ui.set_clip_rect(panel);
            draw::ring(ui, time, grown, if working { shown } else { 1.0 });
            let title = font(Weight::Bold, 52.0);
            draw::text(ui, pos2(28.0, 20.0), 260.0, title, Color32::WHITE, "Hadron");
            if !working {
                self.side(ui);
            }
        });
        if working {
            self.work_panel(ui);
        } else if self.install.is_none() {
            self.setup_panel(ui);
        } else {
            match self.tab {
                Tab::Play => self.play_panel(ui),
                Tab::Updates => self.updates_panel(ui),
                Tab::Files => self.files_panel(ui),
                Tab::Language => self.language_panel(ui),
            }
        }
        if shown >= 1.0
            && let Some(busy) = &mut self.busy
            && let Some(done) = busy.done.take()
        {
            self.busy = None;
            self.finish(&ctx, done);
        }
    }

    /// Le bas du panneau orange : les langues pendant l'installation, puis le menu.
    fn side(&mut self, ui: &Ui) {
        if self.install.is_none() {
            let rows = Lang::ALL.map(|l| (l.name(), l == self.lang, false));
            if let Some(k) = rows_at_bottom(ui, &rows) {
                self.set_language(Lang::ALL[k]);
            }
            return;
        }
        let tabs = [
            (Tab::Play, &texts::PLAY),
            (Tab::Updates, &texts::UPDATES),
            (Tab::Files, &texts::FILES),
            (Tab::Language, &texts::LANGUAGE),
        ];
        let rows = tabs.map(|(tab, name)| {
            let mark = tab == Tab::Updates && self.offer.is_some();
            (self.t(name), tab == self.tab, mark)
        });
        if let Some(k) = rows_at_bottom(ui, &rows) {
            self.tab = tabs[k].0;
            self.notice = None;
        }
    }

    fn work_panel(&self, ui: &Ui) {
        let Some(busy) = &self.busy else { return };
        let y = heading(ui, self.t(busy.title));
        if self.install.is_none() {
            lead(ui, y, self.t(&texts::INSTALLING_WHY));
        } else {
            lead(ui, y, self.t(&texts::KEEP));
        }
    }

    fn setup_panel(&mut self, ui: &Ui) {
        let y = heading(ui, self.t(&texts::TITLE));
        let mut y = lead(ui, y, self.t(&texts::INTRO)) + 14.0;
        for region in Region::ALL {
            y = self.rom_card(ui, y, region) + 14.0;
        }
        self.notice(ui, y);

        // En bas : le dossier, le raccourci, le bouton.
        let small = font(Weight::Medium, 15.0);
        let at = pos2(LEFT, 500.0);
        draw::text(ui, at, 300.0, small, draw::SOFT, self.t(&texts::FOLDER));
        let semi = font(Weight::Semi, 17.0);
        let at = pos2(LEFT, 519.0);
        let r = draw::path(ui, at, 300.0, semi.clone(), draw::WHITE, &self.dir);
        if draw::link(ui, pos2(r.right() + 10.0, 519.0), self.t(&texts::CHANGE)).clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            self.dir = install_dir(&dir);
        }
        let square = Rect::from_min_size(pos2(LEFT, 552.0), vec2(20.0, 20.0));
        let fill = if self.shortcut {
            draw::GO
        } else {
            draw::BUTTON
        };
        ui.painter().rect_filled(square, 0.0, fill);
        if self.shortcut {
            draw::check(ui.painter(), square.center(), 20.0, draw::DARK);
        }
        let label = self.t(&texts::SHORTCUT);
        let r = draw::text(
            ui,
            pos2(LEFT + 29.0, 551.0),
            300.0,
            semi,
            draw::WHITE,
            label,
        );
        if draw::click(ui, square.union(r).expand(3.0), label, true).clicked() {
            self.shortcut = !self.shortcut;
        }
        let ready = matches!(self.roms[0], Rom::Verified(_)) && self.package.is_some();
        let go = draw::go(
            ui,
            pos2(RIGHT, BOTTOM),
            21.0,
            self.t(&texts::INSTALL),
            self.t(&texts::INSTALL),
            ready,
        );
        if go.clicked() {
            self.start_install(ui.ctx());
        }
    }

    /// Une ROM demandée ; rend le bas de sa carte.
    fn rom_card(&mut self, ui: &Ui, top: f32, region: Region) -> f32 {
        let rom = self.roms[region as usize].clone();
        let (name, need, why) = match region {
            Region::Usa => (&texts::USA, &texts::REQUIRED, &texts::USA_WHY),
            Region::Europe => (&texts::EUROPE, &texts::OPTIONAL, &texts::EUROPE_WHY),
        };
        let (fill, chip) = match rom {
            Rom::Verified(_) => (draw::GOOD_CARD, draw::GOOD),
            Rom::Wrong => (draw::BAD_CARD, draw::BAD),
            _ => (draw::CARD, Color32::from_rgb(0x8f, 0xb0, 0xc2)),
        };
        let state = match &rom {
            Rom::Verified(path) => {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                {
                    let space = if self.lang == Lang::Fr { " " } else { "" };
                    format!("{}{space}: {file}", self.t(&texts::VERIFIED))
                }
            }
            Rom::Searching => self.t(&texts::SEARCHING).to_owned(),
            Rom::Checking => self.t(&texts::CHECKING).to_owned(),
            Rom::Wrong => self.t(&texts::WRONG).to_owned(),
            Rom::Missing | Rom::InPlace if region == Region::Usa => {
                self.t(&texts::MISSING).to_owned()
            }
            Rom::Missing | Rom::InPlace => String::new(),
        };
        // Les textes d'abord (ils donnent la hauteur), le fond glissé dessous.
        let back = ui.painter().add(egui::Shape::Noop);
        let (x, width) = (LEFT + 94.0, 380.0);
        let title = font(Weight::Semi, 21.0);
        let at = pos2(x, top + 11.0);
        let r = draw::text(ui, at, width, title, draw::WHITE, self.t(name));
        let at = pos2(r.right() + 10.0, r.top() + 6.0);
        draw::text(
            ui,
            at,
            200.0,
            font(Weight::Medium, 15.0),
            draw::SOFT,
            self.t(need),
        );
        let at = pos2(x, r.bottom() + 1.0);
        let small = font(Weight::Medium, 15.5);
        let mut r = draw::text(ui, at, width, small, draw::SOFT, self.t(why));
        if !state.is_empty() {
            let (at, strong) = (pos2(x, r.bottom() + 2.0), font(Weight::Semi, 15.5));
            r = draw::text(ui, at, width, strong, draw::WHITE, state);
        }
        let bottom = (r.bottom() + 13.0).max(top + 98.0);
        let card = Rect::from_min_max(pos2(LEFT, top), pos2(RIGHT, bottom));
        let under = ui.painter().with_clip_rect(card);
        let good = matches!(rom, Rom::Verified(_));
        let chip_at = pos2(LEFT + 18.0, card.center().y - 32.0);
        ui.painter().set(back, draw::cut_shape(card, 16.0, fill));
        draw::cartridge(&under, chip_at, chip, good);
        let label = self.t(if good { &texts::CHANGE } else { &texts::CHOOSE });
        let at = pos2(RIGHT - 16.0, card.center().y);
        if draw::button(ui, at, label).clicked() {
            self.pick_rom(ui.ctx(), region);
        }
        bottom
    }

    fn pick_rom(&mut self, ctx: &Context, region: Region) {
        let dialog = rfd::FileDialog::new().add_filter("Nintendo DS", &["nds"]);
        if let Some(path) = dialog.pick_file() {
            self.take_file(ctx, path, Some(region));
        }
    }

    fn play_panel(&mut self, ui: &Ui) {
        let Some(install) = &self.install else { return };
        let version = install.state.version.to_string();
        let title = if self.playing {
            &texts::PLAYING
        } else {
            &texts::READY
        };
        let mut y = heading(ui, self.t(title)) + 8.0;
        if let Some(last) = &self.last {
            y = self.last_card(ui, y, last) + 14.0;
        }
        // Le bas des nouveautés : au-dessus du bandeau et de l'annonce, s'il y en a.
        let mut room = 505.0;
        room -= if self.offer.is_some() { 98.0 } else { 0.0 };
        room -= if self.notice.is_some() { 66.0 } else { 0.0 };
        y = self.news_card(ui, y, room, &version);
        // Une version prête : un bandeau orange, impossible à manquer.
        if let Some(offer) = self.offer.clone() {
            y = self.update_banner(ui, y, &offer) + 10.0;
        }
        self.notice(ui, y);

        let semi = font(Weight::Semi, 17.0);
        let (first, second) = (pos2(LEFT, 523.0), pos2(LEFT, 548.0));
        let state = self.update_state();
        let mut at = first;
        if self.offer.is_none() && self.look == Look::Done {
            draw::check(ui.painter(), first + vec2(8.0, 11.0), 19.0, draw::GOOD);
            at.x += 24.0;
        }
        draw::text(ui, at, 380.0, semi, draw::WHITE, state);
        let small = font(Weight::Medium, 16.0);
        draw::text(
            ui,
            second,
            380.0,
            small,
            draw::SOFT,
            format!("Hadron {version}"),
        );
        let ready = !self.playing && matches!(self.roms[0], Rom::InPlace | Rom::Verified(_));
        let corner = pos2(RIGHT, BOTTOM);
        if draw::go(
            ui,
            corner,
            30.0,
            self.t(&texts::PLAY),
            self.t(&texts::START),
            ready,
        )
        .clicked()
        {
            self.play(ui.ctx());
        }
    }

    /// Le rappel de la dernière partie : on ne la choisit pas ici, le jeu montre ses sauvegardes.
    /// Rend son bas.
    fn last_card(&self, ui: &Ui, top: f32, last: &LastGame) -> f32 {
        let card = Rect::from_min_size(pos2(LEFT, top), vec2(RIGHT - LEFT, 74.0));
        draw::cut_card(ui.painter(), card, 14.0, draw::GOOD_CARD);
        let small = font(Weight::Medium, 16.0);
        let (first, second) = (card.min + vec2(20.0, 13.0), card.min + vec2(20.0, 35.0));
        let title = self.t(&texts::LAST_GAME);
        draw::text(ui, first, 400.0, small.clone(), draw::SOFT, title);
        let what = (texts::SAVE_AND_DAY.get(self.lang))
            .replacen("{}", &last.slot.to_string(), 1)
            .replacen("{}", &last.day.to_string(), 1);
        draw::text(
            ui,
            second,
            400.0,
            font(Weight::Semi, 21.0),
            draw::WHITE,
            what,
        );
        let date = chrono::DateTime::<chrono::Local>::from(last.saved);
        let date = date.format("%d/%m/%Y").to_string();
        let at = card.right_center() - vec2(20.0, 0.0);
        let right = egui::Align2::RIGHT_CENTER;
        ui.painter().text(at, right, date, small, draw::SOFT);
        card.bottom()
    }

    /// Les nouveautés de la version installée, autant qu'il en tient au-dessus de `bottom` ; rend
    /// le haut de ce qui suit.
    fn news_card(&self, ui: &Ui, top: f32, bottom: f32, version: &str) -> f32 {
        const TITLE: f32 = 48.0;
        let (width, ink) = (RIGHT - LEFT - 64.0, draw::WHITE);
        let mut end = top + TITLE;
        let mut rows = Vec::new();
        for one in news_in(&self.news, self.lang) {
            let words = font(Weight::Medium, 17.0);
            let row = ui.painter().layout(one.clone(), words, ink, width);
            let next = end + row.size().y + 10.0;
            if next + 8.0 > bottom {
                break;
            }
            rows.push((end, row));
            end = next;
        }
        if rows.is_empty() {
            return top;
        }
        let card = Rect::from_min_max(pos2(LEFT, top), pos2(RIGHT, end + 8.0));
        draw::cut_card(ui.painter(), card, 14.0, draw::CARD);
        let title = texts::NEWS.with(self.lang, version);
        let at = card.min + vec2(20.0, 13.0);
        draw::text(ui, at, width, font(Weight::Semi, 21.0), ink, title);
        for (y, row) in rows {
            let dot = pos2(LEFT + 26.0, y + 11.0);
            ui.painter().circle_filled(dot, 3.5, draw::GO);
            ui.painter().galley(pos2(LEFT + 42.0, y), row, ink);
        }
        card.bottom() + 14.0
    }

    /// Où en sont les mises à jour, en une ligne.
    fn update_state(&self) -> String {
        match (&self.offer, self.look) {
            (Some(offer), _) => texts::UPDATE_READY.with(self.lang, &offer.version().to_string()),
            (None, Look::Looking) => self.t(&texts::LOOKING).to_owned(),
            (None, Look::Done) => self.t(&texts::UP_TO_DATE).to_owned(),
            (None, Look::Unreachable) => self.t(&texts::UNREACHABLE).to_owned(),
        }
    }

    /// Le bandeau d'une version prête, sous les cartes ; rend son bas.
    fn update_banner(&mut self, ui: &Ui, top: f32, offer: &Offer) -> f32 {
        let card = Rect::from_min_size(pos2(LEFT, top), vec2(RIGHT - LEFT, 84.0));
        draw::cut_card(ui.painter(), card, 14.0, draw::ORANGE);
        let label = self.t(&texts::UPDATE);
        let corner = pos2(card.right() - 18.0, card.center().y + 23.0);
        let button = draw::plain(ui, corner, label, !self.playing);
        let room = button.rect.left() - card.left() - 34.0;
        let title = texts::UPDATE_READY.with(self.lang, &offer.version().to_string());
        let at = card.min + vec2(20.0, 11.0);
        draw::text(
            ui,
            at,
            room,
            font(Weight::Semi, 21.0),
            Color32::WHITE,
            title,
        );
        if let Some(first) = offer.news(self.lang).first() {
            draw::lines(ui, card.min + vec2(20.0, 39.0), room, 2, first);
        }
        if button.clicked() {
            self.start_update(ui.ctx());
        }
        card.bottom()
    }

    fn updates_panel(&mut self, ui: &Ui) {
        let corner = pos2(RIGHT, BOTTOM);
        let Some(offer) = self.offer.clone() else {
            let y = heading(ui, &self.update_state());
            let y = lead(ui, y, self.t(&texts::UPDATE_AUTO));
            self.notice(ui, y + 16.0);
            if self.look != Look::Looking
                && draw::button(ui, corner - vec2(0.0, 28.0), self.t(&texts::LOOK_AGAIN)).clicked()
            {
                self.look_online(ui.ctx());
            }
            return;
        };
        let version = offer.version().to_string();
        let y = heading(ui, &texts::UPDATE_READY.with(self.lang, &version));
        let mut y = lead(ui, y, self.t(&texts::KEEP)) + 18.0;
        let news = offer.news(self.lang);
        if !news.is_empty() {
            let title = texts::NEWS.with(self.lang, &version);
            let at = pos2(LEFT, y);
            let r = draw::text(ui, at, 560.0, font(Weight::Semi, 17.0), draw::LINK, title);
            y = r.bottom() + 8.0;
        }
        for one in news {
            let at = pos2(LEFT + 20.0, y);
            let r = draw::text(ui, at, 560.0, font(Weight::Medium, 18.0), draw::WHITE, one);
            let dot = pos2(LEFT + 6.0, y + 12.0);
            ui.painter().circle_filled(dot, 3.0, draw::GO);
            y = r.bottom() + 8.0;
        }
        self.notice(ui, y + 10.0);
        // (Pas pendant le jeu : son programme serait remplacé sous ses pieds.)
        let go = draw::go(
            ui,
            corner,
            21.0,
            self.t(&texts::UPDATE),
            self.t(&texts::UPDATE),
            !self.playing,
        );
        if go.clicked() {
            self.start_update(ui.ctx());
        }
    }

    fn files_panel(&mut self, ui: &Ui) {
        let Some(install) = self.install.clone() else {
            return;
        };
        let mut y = heading(ui, self.t(&texts::FILES)) + 2.0;
        for region in Region::ALL {
            let rom = self.roms[region as usize].clone();
            let name = match region {
                Region::Usa => &texts::USA,
                Region::Europe => &texts::EUROPE,
            };
            let (state, ink) = match rom {
                Rom::Verified(_) => (&texts::VERIFIED, draw::GOOD),
                Rom::InPlace => (&texts::IN_PLACE, draw::GOOD),
                Rom::Checking | Rom::Searching => (&texts::CHECKING, draw::SOFT),
                Rom::Wrong => (&texts::WRONG, draw::BAD),
                Rom::Missing if region == Region::Usa => (&texts::MISSING, draw::BAD),
                Rom::Missing => (&texts::OPTIONAL, draw::SOFT),
            };
            let there = matches!(rom, Rom::Verified(_) | Rom::InPlace);
            let action = match (there, region) {
                (true, Region::Usa) => Some(&texts::REPAIR),
                (true, Region::Europe) => None,
                (false, Region::Usa) => Some(&texts::CHOOSE),
                (false, Region::Europe) => Some(&texts::ADD),
            };
            let action = action.map(|a| self.t(a).to_owned());
            if file_row(ui, &mut y, self.t(name), self.t(state), ink, action) {
                if there {
                    self.start_repair(ui.ctx());
                } else {
                    self.pick_rom(ui.ctx(), region);
                }
            }
        }
        let dir = install.saves_dir();
        let action = Some(self.t(&texts::OPEN_FOLDER).to_owned());
        let shown = dir.display().to_string();
        if file_row(
            ui,
            &mut y,
            self.t(&texts::SAVES),
            &shown,
            draw::SOFT,
            action,
        ) && let Err(error) = open_folder(&dir)
        {
            self.fail(&error);
        }
        let previous = install.previous().filter(|_| !self.playing);
        let action = previous
            .as_ref()
            .map(|(v, _)| texts::BACK_TO.with(self.lang, &v.to_string()));
        let name = format!("Hadron {}", install.state.version);
        let state = self.update_state();
        if file_row(ui, &mut y, &name, &state, draw::SOFT, action)
            && let Some((_, path)) = previous
        {
            let key = self.env.key;
            let get = move |_: &dyn Fn(Event)| Package::read(&path, &key);
            self.start_apply(ui.ctx(), &texts::UPDATING, None, get);
        }
        self.notice(ui, y + 14.0);
    }

    fn language_panel(&mut self, ui: &Ui) {
        let mut y = heading(ui, self.t(&texts::LANGUAGE)) + 8.0;
        for lang in Lang::ALL {
            let r = Rect::from_min_size(pos2(LEFT, y), vec2(320.0, 42.0));
            if menu_row(ui, r, lang.name(), lang == self.lang, draw::ORANGE) {
                self.set_language(lang);
            }
            y = r.bottom() + 2.0;
        }
        lead(ui, y + 14.0, self.t(&texts::CLICK_LANGUAGE));
    }

    /// La dernière nouvelle, bonne ou mauvaise.
    fn notice(&self, ui: &Ui, y: f32) {
        let text = match &self.notice {
            Some((good, text)) => Some((*good, text.as_str())),
            None if self.install.is_none() && self.package.is_none() => {
                Some((false, self.t(&texts::NO_PACKAGE)))
            }
            None => None,
        };
        if let Some((good, text)) = text {
            let ink = if good { draw::GOOD } else { draw::BAD };
            let small = font(Weight::Semi, 16.0);
            // Trois lignes au plus : au-delà (un long chemin), le journal a tout.
            let mut job = egui::text::LayoutJob::simple(text.to_owned(), small, ink, 590.0);
            job.wrap.max_rows = 3;
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(pos2(LEFT, y), galley, ink);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            self.receive(ctx, event);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if self.busy.is_none() {
            for path in dropped.into_iter().map(|f| f.path().to_owned()) {
                self.take_file(&ctx, path, None);
            }
        }
        // De retour sur la fenêtre : un paquet a pu arriver entre-temps.
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused && self.busy.is_none() && self.offer.is_none() {
            self.look_for_updates(&ctx);
            if self.install.is_some() && self.looked.elapsed() > LOOK_EVERY {
                self.look_online(&ctx);
            }
        }
        self.focused = focused;
        self.paint(ui);
        // L'anneau tourne quand on le regarde, au repos sinon.
        if focused && !self.playing {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
}

/// Le titre d'un panneau ; rend son bas.
fn heading(ui: &Ui, title: &str) -> f32 {
    let at = pos2(LEFT, 24.0);
    draw::text(ui, at, 590.0, font(Weight::Semi, 34.0), draw::WHITE, title).bottom() + 4.0
}

fn lead(ui: &Ui, y: f32, words: &str) -> f32 {
    let at = pos2(LEFT, y);
    draw::text(ui, at, 570.0, font(Weight::Medium, 17.0), draw::SOFT, words).bottom()
}

/// Une ligne de menu ; vrai si elle vient d'être choisie.
fn menu_row(ui: &Ui, r: Rect, name: &str, on: bool, fill: Color32) -> bool {
    let response = draw::click(ui, r, name, true);
    if on {
        ui.painter().rect_filled(r, 0.0, fill);
    } else if response.hovered() {
        let over = Color32::WHITE.gamma_multiply(0.12);
        ui.painter().rect_filled(r, 0.0, over);
    }
    let at = r.left_center() + vec2(12.0, 0.0);
    let left = egui::Align2::LEFT_CENTER;
    let semi = font(Weight::Semi, 18.0);
    ui.painter().text(at, left, name, semi, Color32::WHITE);
    response.clicked()
}

/// Les lignes (nom, choisie, point blanc) en bas du panneau orange ; rend celle qu'on choisit.
fn rows_at_bottom(ui: &Ui, rows: &[(&str, bool, bool)]) -> Option<usize> {
    const HIGH: f32 = 40.0;
    let mut chosen = None;
    let top = BOTTOM - HIGH * rows.len() as f32;
    for (k, &(name, on, mark)) in rows.iter().enumerate() {
        let at = pos2(28.0, top + HIGH * k as f32);
        let r = Rect::from_min_size(at, vec2(240.0, HIGH));
        if menu_row(ui, r, name, on, draw::NIGHT) {
            chosen = Some(k);
        }
        if mark {
            let night = egui::Stroke::new(3.0, draw::NIGHT);
            let at = r.right_center() - vec2(18.0, 0.0);
            ui.painter().circle(at, 7.0, Color32::WHITE, night);
        }
    }
    chosen
}

/// Une ligne de « Fichiers du jeu » ; vrai si son bouton vient d'être pressé.
fn file_row(
    ui: &Ui,
    y: &mut f32,
    name: &str,
    state: &str,
    ink: Color32,
    action: Option<String>,
) -> bool {
    let top = *y;
    let semi = font(Weight::Semi, 20.0);
    draw::text(ui, pos2(LEFT, top + 12.0), 380.0, semi, draw::WHITE, name);
    let small = font(Weight::Medium, 16.0);
    let r = draw::text(ui, pos2(LEFT, top + 38.0), 370.0, small, ink, state);
    let bottom = r.bottom() + 12.0;
    draw::rule(ui, LEFT..=RIGHT, bottom);
    *y = bottom;
    let at = pos2(RIGHT, (top + bottom) / 2.0);
    action.is_some_and(|label| draw::button(ui, at, &label).clicked())
}

/// Montre un dossier dans l'explorateur du système.
fn open_folder(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tool = if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    std::process::Command::new(tool).arg(dir).spawn()?;
    Ok(())
}
