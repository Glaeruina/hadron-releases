//! L'interface jouée sans fenêtre (`egui_kittest`) : on clique sur les boutons par leur nom, comme un
//! joueur. Les photos : `cargo test -p hadron-launcher -- --ignored photos` → `out/launcher/`.

use std::time::Instant;

use ed25519_compact::KeyPair;
use eframe::egui_wgpu;
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::install::State;
use crate::package::{GAME, tests::sample};
use crate::test_dir;

type Window = Harness<'static, App>;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn window(exe: PathBuf, dirs: Vec<PathBuf>, install_dir: PathBuf, key: &KeyPair) -> Window {
    // (Rien en ligne : aucun essai ne sort de la machine.)
    window_at(exe, dirs, install_dir, key, "file:///nulle-part".to_owned())
}

/// Comme [`window`], les versions publiées à l'adresse `releases`.
fn window_at(
    exe: PathBuf,
    dirs: Vec<PathBuf>,
    install_dir: PathBuf,
    key: &KeyPair,
    releases: String,
) -> Window {
    let env = Env {
        exe,
        dirs,
        install_dir,
        language: Lang::Fr,
        key: key.pk,
        releases,
        relaunch: false,
    };
    // Les photos : la vraie carte graphique (le dessin par le processeur, que l'outil préfère, perd
    // son périphérique sur ce Windows).
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = egui_wgpu::wgpu::Backends::PRIMARY;
    Harness::builder()
        .with_size(SIZE)
        .wgpu_setup(egui_wgpu::WgpuSetup::CreateNew(setup))
        .build_eframe(move |cc| App::new(&cc.egui_ctx, env))
}

/// Joue des images jusqu'à ce que `ready` soit vrai.
fn until(w: &mut Window, what: &str, ready: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !ready(w.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "attente : {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
        w.step();
    }
    w.run_steps(2);
}

fn click(w: &mut Window, label: &str) {
    w.get_by_label(label).click();
    w.run_steps(2);
}

/// Un dossier installé en version `version`, avec de fausses ROM.
fn installed(name: &str, version: &str, key: &KeyPair) -> PathBuf {
    let dir = test_dir(name);
    for sub in ["rom", "parties", "versions"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("rom/cra-usa.nds"), b"fausse").unwrap();
    let package = Package::open(sample(version, key), &key.pk).unwrap();
    let state = State {
        version: package.label.version.clone(),
        language: Lang::Fr,
    };
    let mut install = Install {
        dir: dir.clone(),
        state,
    };
    install.apply(&package).unwrap();
    dir
}

/// De l'installateur à l'accueil : la ROM trouvée toute seule, « Installer », puis « Jouer » prêt.
/// Avec les vraies ROM du dépôt ; ignoré sans elles.
#[test]
fn the_installer_finds_the_game_and_installs_it() {
    let roms = repo().join("rom");
    if !roms.join("cra-usa.nds").is_file() {
        eprintln!("ROM absente : test ignoré.");
        return;
    }
    let key = KeyPair::generate();
    let dir = test_dir("installation");
    let exe = dir.join("Hadron-1.0.exe");
    let installer = package::attach(b"launcher".to_vec(), &sample("1.0", &key));
    std::fs::write(&exe, installer).unwrap();
    let to = dir.join("Jeux").join("Hadron");
    let mut w = window(exe, vec![roms.clone()], to.clone(), &key);
    until(&mut w, "les ROM", |a| !a.roms.contains(&Rom::Searching));
    // Le raccourci écrirait sur le vrai Bureau.
    click(&mut w, "Raccourci sur le bureau");
    assert!(!w.state().shortcut);
    click(&mut w, "Installer");
    assert!(w.state().busy.is_some());
    until(&mut w, "l'installation", |a| a.busy.is_none());
    assert_eq!(w.state().notice, None);
    w.get_by_label("Lancer le jeu");
    assert_eq!(std::fs::read(to.join(GAME)).unwrap(), b"jeu 1.0");
    assert!(to.join("rom/cra-usa.nds").is_file());
    let europe = roms.join("cra-europe.nds").is_file();
    assert_eq!(to.join("rom/cra-europe.nds").is_file(), europe);
    if europe {
        let settings = std::fs::read_to_string(to.join("reglages.toml")).unwrap();
        assert_eq!(settings, "language = \"french\"\n");
    }
}

/// Une mise à jour posée dans Téléchargements : proposée, prise, puis le retour en arrière.
#[test]
fn an_update_in_downloads_is_offered_and_can_be_undone() {
    let key = KeyPair::generate();
    let dir = installed("accueil", "1.0", &key);
    let downloads = test_dir("telechargements");
    std::fs::write(downloads.join("recu.hadron"), sample("1.1", &key)).unwrap();
    let mut w = window(dir.join(LAUNCHER), vec![downloads], dir.clone(), &key);
    until(&mut w, "le paquet", |a| a.offer.is_some());
    click(&mut w, "Mises à jour");
    click(&mut w, "Mettre à jour");
    until(&mut w, "la mise à jour", |a| a.busy.is_none());
    assert_eq!(std::fs::read(dir.join(GAME)).unwrap(), b"jeu 1.1");
    assert!(w.state().offer.is_none() && w.state().notice.is_none());
    click(&mut w, "Fichiers du jeu");
    click(&mut w, "Revenir à la 1.0");
    until(&mut w, "le retour", |a| a.busy.is_none());
    assert_eq!(std::fs::read(dir.join(GAME)).unwrap(), b"jeu 1.0");
}

/// L'installateur d'une version plus récente, lancé alors que le jeu est déjà là : l'accueil, avec la
/// mise à jour ; un vieil installateur ne propose rien.
#[test]
fn an_installer_run_again_finds_the_game() {
    let key = KeyPair::generate();
    let dir = installed("deja_la", "1.1", &key);
    let from = test_dir("deja_la_installateurs");
    for (version, offered) in [("1.0", None), ("1.2", Some("1.2"))] {
        let exe = from.join(format!("Hadron-{version}.exe"));
        let installer = package::attach(b"launcher".to_vec(), &sample(version, &key));
        std::fs::write(&exe, installer).unwrap();
        let w = window(exe, vec![], dir.clone(), &key);
        assert!(w.state().install.is_some());
        let offer = w.state().offer.as_ref().map(|o| o.version().to_string());
        assert_eq!(offer.as_deref(), offered);
    }
}

/// À l'ouverture, une version plus récente en ligne : le bandeau, un clic, téléchargée et installée.
#[test]
fn an_online_update_is_seen_at_the_opening_and_taken() {
    let key = KeyPair::generate();
    let dir = installed("ligne", "1.0", &key);
    let base = crate::online::tests::publish(&test_dir("ligne_page"), "1.3", &sample("1.3", &key));
    let mut w = window_at(dir.join(LAUNCHER), vec![], dir.clone(), &key, base);
    until(&mut w, "la réponse", |a| a.look != Look::Looking);
    assert_eq!((w.state().look, w.state().tab), (Look::Done, Tab::Play));
    w.run_steps(2);
    click(&mut w, "Mettre à jour");
    until(&mut w, "la mise à jour", |a| a.busy.is_none());
    assert_eq!(w.state().notice, None);
    assert!(w.state().offer.is_none());
    assert_eq!(std::fs::read(dir.join(GAME)).unwrap(), b"jeu 1.3");
    assert!(!dir.join("versions/telechargement.part").exists());
}

/// En ligne, un paquet d'une autre clé, ou une vieille version annoncée comme neuve : refusés, le
/// jeu intact.
#[test]
fn a_lying_page_installs_nothing() {
    let (key, other) = (KeyPair::generate(), KeyPair::generate());
    for (name, package) in [
        ("page_etrangere", sample("1.3", &other)),
        ("page_ancienne", sample("0.9", &key)),
    ] {
        let dir = installed(&format!("{name}_jeu"), "1.0", &key);
        let base = crate::online::tests::publish(&test_dir(name), "1.3", &package);
        let mut w = window_at(dir.join(LAUNCHER), vec![], dir.clone(), &key, base);
        until(&mut w, "la réponse", |a| a.look != Look::Looking);
        w.run_steps(2);
        click(&mut w, "Mettre à jour");
        until(&mut w, "le refus", |a| {
            a.notice.is_some() && a.busy.is_none()
        });
        assert_eq!(std::fs::read(dir.join(GAME)).unwrap(), b"jeu 1.0", "{name}");
    }
}

/// Une version d'essai refaite sous le même numéro, donnée à la main : proposée ; la même, non.
#[test]
fn the_same_number_with_another_content_is_offered() {
    let key = KeyPair::generate();
    let dir = installed("refaite", "1.0", &key);
    let version = Version::try_from("1.0".to_owned()).unwrap();
    let files = [
        (LAUNCHER, b"launcher 1.0".to_vec()),
        (GAME, b"refait".to_vec()),
    ];
    let again = package::build(version, Default::default(), &files, &key.sk).unwrap();
    for (bytes, offered) in [(sample("1.0", &key), false), (again, true)] {
        let given = dir.join("donne.hadron");
        std::fs::write(&given, bytes).unwrap();
        let mut w = window(dir.join(LAUNCHER), vec![], dir.clone(), &key);
        w.run_steps(2);
        let ctx = w.ctx.clone();
        w.state_mut().take_file(&ctx, given, None);
        let end = std::time::Instant::now() + Duration::from_millis(400);
        while std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
            w.step();
        }
        assert_eq!(w.state().offer.is_some(), offered);
    }
}

/// Un paquet d'une autre clé, donné à la main : refusé, rien ne change.
#[test]
fn a_foreign_package_is_refused() {
    let key = KeyPair::generate();
    let dir = installed("etranger", "1.0", &key);
    let bad = dir.join("faux.hadron");
    std::fs::write(&bad, sample("9.0", &KeyPair::generate())).unwrap();
    let mut w = window(dir.join(LAUNCHER), vec![dir.clone()], dir.clone(), &key);
    let ctx = w.ctx.clone();
    w.state_mut().take_file(&ctx, bad, None);
    until(&mut w, "le refus", |a| a.notice.is_some());
    assert!(w.state().offer.is_none());
    assert_eq!(std::fs::read(dir.join(GAME)).unwrap(), b"jeu 1.0");
}

/// La langue choisie est retenue d'une fois sur l'autre.
#[test]
fn choices_are_remembered() {
    let key = KeyPair::generate();
    let dir = installed("choix", "1.0", &key);
    let mut w = window(dir.join(LAUNCHER), vec![], dir.clone(), &key);
    w.run_steps(2);
    click(&mut w, "Langue");
    click(&mut w, "Deutsch");
    w.get_by_label("Spieldateien");
    let state = Install::open(&dir).unwrap().state;
    assert_eq!(state.language, Lang::De);
}

/// Un jeu qui ne démarre pas (le faux programme de l'essai) : dit, sans bloquer le launcher.
#[test]
fn a_game_that_does_not_start_is_reported() {
    let key = KeyPair::generate();
    let dir = installed("panne", "1.0", &key);
    let mut w = window(dir.join(LAUNCHER), vec![], dir, &key);
    w.run_steps(2);
    click(&mut w, "Lancer le jeu");
    until(&mut w, "l'erreur", |a| a.notice.is_some());
    assert!(!w.state().playing);
}

/// La vraie livraison (`release -- <version>`), avec les vraies ROM et la vraie clé : l'installateur
/// s'installe, et le jeu posé démarre (il refuse un mauvais emplacement avant d'ouvrir une fenêtre).
#[test]
#[ignore = "demande out/livraison/ (cargo run -p hadron-launcher --bin release -- <version>)"]
fn the_delivered_installer_works() {
    // Le dernier installateur fabriqué.
    let exe = (std::fs::read_dir(repo().join("out/livraison"))
        .unwrap()
        .flatten())
    .filter(|f| f.path().extension().is_some_and(|e| e == "exe"))
    .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
    .expect("aucun installateur")
    .path();
    let dir = test_dir("livraison").join("Hadron");
    let env = Env {
        exe,
        dirs: vec![repo().join("rom")],
        install_dir: dir.clone(),
        language: Lang::Fr,
        key: package::public_key().unwrap(),
        releases: "file:///nulle-part".to_owned(),
        relaunch: false,
    };
    let mut w = Harness::builder()
        .with_size(SIZE)
        .build_eframe(move |cc| App::new(&cc.egui_ctx, env));
    until(&mut w, "les ROM", |a| !a.roms.contains(&Rom::Searching));
    click(&mut w, "Raccourci sur le bureau");
    click(&mut w, "Installer");
    until(&mut w, "l'installation", |a| a.busy.is_none());
    assert_eq!(w.state().notice, None);
    let launcher = std::fs::read(dir.join(LAUNCHER)).unwrap();
    let built = repo().join("target/livraison/release/hadron-launcher.exe");
    assert!(
        launcher == std::fs::read(built).unwrap(),
        "le launcher posé"
    );
    let mut game = std::process::Command::new(dir.join(GAME));
    let said = game.args(["--slot", "9"]).output().unwrap();
    let said = String::from_utf8_lossy(&said.stderr);
    assert!(said.contains("--slot : numéro d'emplacement"), "{said}");
}

/// Les photos de chaque écran, dans les cinq langues, à regarder.
#[test]
#[ignore = "photos : écrit out/launcher/"]
fn photos() {
    let out = repo().join("out/launcher");
    std::fs::create_dir_all(&out).unwrap();
    let key = KeyPair::generate();
    let shoot = |w: &mut Window, name: &str| {
        w.run_steps(40);
        w.render().expect("photo").save(out.join(name)).unwrap();
    };
    let found = |name: &str| Rom::Verified(PathBuf::from(name));
    let sample = |v: &str| Package::open(sample(v, &key), &key.pk).unwrap();
    let place = PathBuf::from(r"C:\Users\Exemple\AppData\Local\Programs\Hadron");
    for lang in Lang::ALL {
        let l = lang.code();
        let empty = test_dir("photos_vides");
        let mut w = window(empty.join("Hadron.exe"), vec![], place.clone(), &key);
        w.run_steps(2);
        w.state_mut().lang = lang;
        shoot(&mut w, &format!("{l}_1_sans_paquet.png"));
        w.state_mut().package = Some(sample("1.0"));
        w.state_mut().roms = [found("My game (USA).nds"), Rom::Missing];
        shoot(&mut w, &format!("{l}_2_pret.png"));
        w.state_mut().roms = [Rom::Wrong, found("My game (Europe).nds")];
        shoot(&mut w, &format!("{l}_3_refuse.png"));
        w.state_mut().start(&texts::INSTALLING);
        w.state_mut().busy.as_mut().unwrap().progress = 0.63;
        shoot(&mut w, &format!("{l}_4_installe.png"));

        let dir = installed("photos", "1.0", &key);
        let mut w = window(dir.join(LAUNCHER), vec![], dir, &key);
        w.run_steps(2);
        w.state_mut().lang = lang;
        shoot(&mut w, &format!("{l}_5_premiere_fois.png"));
        w.state_mut().last = Some(LastGame {
            slot: 1,
            day: 21,
            saved: std::time::SystemTime::now(),
        });
        let notes = std::fs::read_to_string(repo().join("crates/hadron-launcher/notes/1.0.toml"));
        w.state_mut().news = toml::from_str(&notes.unwrap()).unwrap();
        w.state_mut().look = Look::Done;
        shoot(&mut w, &format!("{l}_5_jouer.png"));
        let mut offer = sample("1.1");
        offer.label.news = w.state().news.clone();
        w.state_mut().offer = Some(Offer::Here(offer));
        shoot(&mut w, &format!("{l}_5_bandeau.png"));
        let error = anyhow::anyhow!("hadron-client.exe : programme introuvable");
        w.state_mut().fail(&error);
        shoot(&mut w, &format!("{l}_6_erreur.png"));
        w.state_mut().notice = None;
        w.state_mut().tab = Tab::Updates;
        shoot(&mut w, &format!("{l}_7_mise_a_jour.png"));
        w.state_mut().tab = Tab::Files;
        shoot(&mut w, &format!("{l}_8_fichiers.png"));
        w.state_mut().tab = Tab::Language;
        shoot(&mut w, &format!("{l}_9_langue.png"));
        w.state_mut().offer = None;
        w.state_mut().tab = Tab::Updates;
        shoot(&mut w, &format!("{l}_a_a_jour.png"));
    }
}
