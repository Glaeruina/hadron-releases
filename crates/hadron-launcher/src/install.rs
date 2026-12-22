//! Le dossier du jeu : l'installer, changer sa version, lire ses parties, lancer le jeu.
//!
//! ```text
//! Hadron/
//!   Hadron.exe  hadron-client.exe  launcher.toml  reglages.toml  hadron.log  licences.txt
//!   rom/       cra-usa.nds, cra-europe.nds
//!   parties/   partie1.sav à partie3.sav (de vraies sauvegardes de console)
//!   versions/  1.0.hadron, 1.1.hadron (la version en cours et celle d'avant)
//! ```
//!
//! Une mise à jour n'écrit que les deux programmes et `versions/` : jamais les parties, les
//! réglages ni les ROM.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::Context;
use serde::{Deserialize, Serialize};

use crate::package::{EXTENSION, GAME, LAUNCHER, Package, Version};
use crate::roms::{self, Region};
use crate::texts::Lang;

const STATE: &str = "launcher.toml";
/// Les licences de Hadron et de ses bibliothèques, écrites par l'atelier (`bin/release.rs`). Dans
/// le launcher et non dans le paquet : un launcher 1.3 refuse un paquet qui porte un autre fichier
/// que nos deux programmes.
const LICENCES: &str = include_str!("../assets/licences.txt");
/// Le nombre d'emplacements du jeu (`hadron_client::slot_picker::SLOTS`).
const SLOTS: usize = 3;

/// Ce que le launcher retient, dans `launcher.toml` ; ce fichier dit aussi qu'un dossier est
/// installé.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub version: Version,
    pub language: Lang,
}

/// La dernière partie, telle que l'accueil la rappelle.
#[derive(Clone, Debug, PartialEq)]
pub struct LastGame {
    /// Son emplacement (1 à 3) et son jour de l'histoire.
    pub slot: usize,
    pub day: u32,
    pub saved: std::time::SystemTime,
}

/// Un dossier installé.
#[derive(Clone, Debug)]
pub struct Install {
    pub dir: PathBuf,
    pub state: State,
}

/// Ce que demande une installation.
pub struct Order {
    pub dir: PathBuf,
    pub usa: PathBuf,
    pub europe: Option<PathBuf>,
    pub package: Package,
    pub language: Lang,
    pub shortcut: bool,
}

/// Pose les licences à côté du jeu, si elles n'y sont pas déjà telles quelles.
fn write_licences(dir: &Path) -> anyhow::Result<()> {
    let path = dir.join("licences.txt");
    if std::fs::read(&path).is_ok_and(|old| old == LICENCES.as_bytes()) {
        return Ok(());
    }
    replace(&path, LICENCES.as_bytes())
}

impl Install {
    /// Le dossier `dir`, s'il est installé.
    pub fn open(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join(STATE)).ok()?;
        let state: State = toml::from_str(&text).ok()?;
        // Le programme remplacé la dernière fois, qui tournait encore : effacé maintenant.
        let _ = std::fs::remove_file(dir.join(LAUNCHER).with_extension("old"));
        let _ = write_licences(dir);
        Some(Self {
            dir: dir.to_owned(),
            state,
        })
    }

    /// Installe tout ; `progress` reçoit l'avancement, de 0 à 1.
    pub fn create(order: &Order, mut progress: impl FnMut(f32)) -> anyhow::Result<Self> {
        let dir = &order.dir;
        for sub in ["rom", "parties", "versions"] {
            let path = dir.join(sub);
            std::fs::create_dir_all(&path).with_context(|| format!("{}", path.display()))?;
        }
        let europe = order.europe.as_deref().map(|p| (Region::Europe, p));
        let games: Vec<_> = [(Region::Usa, order.usa.as_path())]
            .into_iter()
            .chain(europe)
            .collect();
        // Les ROM font presque tout le travail ; les programmes, le dernier vingtième.
        let total = roms::total_size(games.iter().map(|g| g.0)) as f32 / 0.95;
        let mut done = 0;
        for &(region, from) in &games {
            roms::copy(
                from,
                &dir.join("rom").join(region.file_name()),
                region,
                |n| {
                    done += n;
                    progress(done as f32 / total);
                },
            )?;
        }
        // La langue du jeu suit celle du launcher, si la ROM Europe la permet ; des réglages déjà
        // là (une réinstallation) restent ceux du joueur.
        let settings = dir.join("reglages.toml");
        if order.europe.is_some() && order.language != Lang::En && !settings.exists() {
            let line = format!("language = \"{}\"\n", order.language.game_name());
            std::fs::write(&settings, line)?;
        }
        let mut install = Self {
            dir: dir.clone(),
            state: State {
                version: order.package.label.version.clone(),
                language: order.language,
            },
        };
        install.apply(&order.package)?;
        write_licences(dir)?;
        if order.shortcut {
            let desktop = dirs::desktop_dir().context("pas de Bureau")?;
            install.shortcut(&desktop.join("Hadron.lnk"))?;
        }
        progress(1.0);
        Ok(install)
    }

    pub fn save_state(&self) -> anyhow::Result<()> {
        replace(
            &self.dir.join(STATE),
            toml::to_string(&self.state)?.as_bytes(),
        )
    }

    /// Passe à la version de `package` : mise à jour, réparation ou retour en arrière. Rend vrai
    /// si le launcher lui-même a changé (il faut le relancer).
    pub fn apply(&mut self, package: &Package) -> anyhow::Result<bool> {
        // Tout est déballé avant d'écrire : un paquet coupé ne touche à rien.
        let files = package.files()?;
        let version = &package.label.version;
        let kept = self.package_path(version);
        if !kept.exists() || std::fs::read(&kept)? != package.bytes {
            replace(&kept, &package.bytes)?;
        }
        let mut relaunch = false;
        for (name, content) in &files {
            let path = self.dir.join(name);
            if std::fs::read(&path).is_ok_and(|old| old == *content) {
                continue;
            }
            relaunch |= *name == LAUNCHER;
            replace(&path, content)?;
        }
        let before = std::mem::replace(&mut self.state.version, version.clone());
        self.save_state()?;
        // Seulement la version en cours et celle d'avant.
        let keep = [&before, version].map(|v| self.package_path(v));
        if before != *version {
            for path in roms::files_with_extension(&self.dir.join("versions"), EXTENSION, 0) {
                if !keep.contains(&path) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(relaunch)
    }

    fn package_path(&self, version: &Version) -> PathBuf {
        let name = format!("{version}.{EXTENSION}");
        self.dir.join("versions").join(name)
    }

    /// Le fichier du paquet de la version en cours (pour réparer).
    pub fn current_package(&self) -> PathBuf {
        self.package_path(&self.state.version)
    }

    /// L'autre version gardée, s'il y en a une plus ancienne : (numéro, fichier).
    pub fn previous(&self) -> Option<(Version, PathBuf)> {
        roms::files_with_extension(&self.dir.join("versions"), EXTENSION, 0)
            .into_iter()
            .filter_map(|p| {
                let name = p.file_stem()?.to_str()?.to_owned();
                Some((Version::try_from(name).ok()?, p))
            })
            .filter(|(v, _)| *v < self.state.version)
            .max()
    }

    pub fn rom(&self, region: Region) -> PathBuf {
        self.dir.join("rom").join(region.file_name())
    }

    pub fn saves_dir(&self) -> PathBuf {
        self.dir.join("parties")
    }

    /// La partie enregistrée la dernière, parmi celles qu'on peut reprendre : celle qu'ouvre le
    /// réglage *Quick start* du jeu (`hadron_client::slot_picker::latest_slot`).
    pub fn last_game(&self) -> Option<LastGame> {
        let read = |slot: usize| {
            let path = self.saves_dir().join(format!("partie{slot}.sav"));
            let save = hadron_formats::read_save(&std::fs::read(&path).ok()?).ok()?;
            let game = save.game.filter(|game| game.state > 0 && !save.broken)?;
            Some(LastGame {
                saved: std::fs::metadata(&path).ok()?.modified().ok()?,
                slot,
                day: hadron_assets::game_day(&game.to_bytes()),
            })
        };
        (1..=SLOTS).filter_map(read).max_by_key(|game| game.saved)
    }

    /// Lance le jeu, qui montre ses sauvegardes. Ce qu'il écrit va dans `hadron.log`.
    pub fn play(&self) -> anyhow::Result<Child> {
        std::fs::create_dir_all(self.saves_dir())?;
        let log = std::fs::File::create(self.log())?;
        let mut game = Command::new(self.dir.join(GAME));
        game.arg("--game")
            .arg("--slots")
            .arg(self.saves_dir().join("partie"))
            .arg(self.rom(Region::Usa))
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log);
        hide_console(&mut game);
        game.spawn().with_context(|| GAME.to_owned())
    }

    pub fn log(&self) -> PathBuf {
        self.dir.join("hadron.log")
    }

    /// Le raccourci `link`, par l'outil de Windows (`WScript.Shell`). Les chemins passent par
    /// l'environnement, jamais dans le texte de la commande : une apostrophe dans un nom de dossier
    /// n'y change rien.
    #[cfg(windows)]
    fn shortcut(&self, link: &Path) -> anyhow::Result<()> {
        let mut tool = Command::new("powershell.exe");
        tool.args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(
                "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:HADRON_LINK); \
                 $s.TargetPath = $env:HADRON_EXE; $s.WorkingDirectory = $env:HADRON_DIR; $s.Save()",
            )
            .env("HADRON_LINK", link)
            .env("HADRON_EXE", self.dir.join(LAUNCHER))
            .env("HADRON_DIR", &self.dir);
        hide_console(&mut tool);
        let done = tool.output().context("raccourci")?;
        let said = String::from_utf8_lossy(&done.stderr);
        anyhow::ensure!(
            done.status.success() && said.trim().is_empty(),
            "raccourci : {said}"
        );
        Ok(())
    }

    #[cfg(not(windows))]
    fn shortcut(&self, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Pas de fenêtre de console autour du programme lancé.
pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Écrit `path` d'un coup : à côté d'abord, puis à sa place. Un programme qui tourne ne se remplace
/// pas, mais Windows le laisse changer de nom : il devient `.old` et le neuf prend sa place.
fn replace(path: &Path, content: &[u8]) -> anyhow::Result<()> {
    let new = path.with_extension("new");
    std::fs::write(&new, content).with_context(|| format!("{}", new.display()))?;
    if std::fs::rename(&new, path).is_err() {
        let old = path.with_extension("old");
        let _ = std::fs::remove_file(&old);
        let context = || format!("{} : impossible à remplacer", path.display());
        std::fs::rename(path, &old).with_context(context)?;
        if let Err(error) = std::fs::rename(&new, path) {
            // L'ancien reprend sa place.
            std::fs::rename(&old, path)?;
            return Err(error).with_context(context);
        }
    }
    Ok(())
}

/// Le dossier où installer, d'après celui que le joueur a choisi : toujours un dossier « Hadron »,
/// pour ne jamais répandre nos fichiers au milieu des siens.
pub fn install_dir(picked: &Path) -> PathBuf {
    if picked
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("hadron"))
    {
        picked.to_owned()
    } else {
        picked.join("Hadron")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::tests::sample;
    use crate::test_dir;
    use ed25519_compact::KeyPair;

    fn package(version: &str) -> Package {
        let key = KeyPair::generate();
        Package::open(sample(version, &key), &key.pk).unwrap()
    }

    fn installed(name: &str) -> Install {
        let dir = test_dir(name);
        for sub in ["rom", "parties", "versions"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let state = State {
            version: package("1.0").label.version,
            language: Lang::Fr,
        };
        let mut install = Install { dir, state };
        install.apply(&package("1.0")).unwrap();
        install
    }

    /// Mise à jour, retour en arrière : les programmes changent, le reste ne bouge pas ; deux
    /// versions gardées au plus.
    #[test]
    fn a_new_version_replaces_the_programs_and_nothing_else() {
        let mut install = installed("mise_a_jour");
        let save = install.saves_dir().join("partie1.sav");
        std::fs::write(&save, b"ma partie").unwrap();
        std::fs::write(install.dir.join("reglages.toml"), "volume = 3\n").unwrap();
        assert_eq!(install.previous(), None);
        for v in ["1.1", "1.2"] {
            assert!(install.apply(&package(v)).unwrap(), "le launcher change");
            let game = std::fs::read(install.dir.join(GAME)).unwrap();
            assert_eq!(game, format!("jeu {v}").as_bytes());
        }
        let (previous, path) = install.previous().unwrap();
        assert_eq!(previous.to_string(), "1.1");
        assert!(path.is_file());
        let versions = roms::files_with_extension(&install.dir.join("versions"), EXTENSION, 0);
        assert_eq!(versions.len(), 2, "{versions:?}");
        install.apply(&package("1.1")).unwrap();
        assert_eq!(std::fs::read(&save).unwrap(), b"ma partie");
        let settings = std::fs::read_to_string(install.dir.join("reglages.toml"));
        assert_eq!(settings.unwrap(), "volume = 3\n");
        // Les licences arrivent à l'ouverture : la mise à jour, elle, est faite par l'ancien
        // launcher, qui ne les connaît pas.
        let licences = install.dir.join("licences.txt");
        assert!(!licences.exists());
        let again = Install::open(&install.dir).unwrap();
        assert_eq!(again.state, install.state);
        let licences = std::fs::read_to_string(licences).unwrap();
        assert!(licences.contains("GNU GENERAL PUBLIC LICENSE"));
        assert_eq!(again.state.version.to_string(), "1.1");
    }

    /// Réparer : un programme abîmé redevient celui du paquet gardé.
    #[test]
    fn repairing_puts_the_programs_back() {
        let mut install = installed("reparer");
        let game = install.dir.join(GAME);
        std::fs::write(&game, b"casse").unwrap();
        assert!(!install.apply(&package("1.0")).unwrap(), "launcher intact");
        assert_eq!(std::fs::read(&game).unwrap(), b"jeu 1.0");
    }

    /// Un programme qui tourne est remplacé quand même (le cas du launcher).
    #[cfg(windows)]
    #[test]
    fn a_running_program_is_replaced() {
        let dir = test_dir("en_marche");
        let exe = dir.join(LAUNCHER);
        let system = std::env::var("SystemRoot").unwrap();
        std::fs::copy(Path::new(&system).join("System32/PING.EXE"), &exe).unwrap();
        let mut run = Command::new(&exe);
        run.args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null());
        let mut run = run.spawn().unwrap();
        let replaced = replace(&exe, b"neuf");
        run.kill().unwrap();
        run.wait().unwrap();
        replaced.unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"neuf");
        assert!(exe.with_extension("old").exists());
    }

    /// Un dossier avec une apostrophe, un espace et un accent : le raccourci s'écrit quand même.
    #[cfg(windows)]
    #[test]
    fn the_shortcut_is_written() {
        let install = installed("l'été d'Hadron");
        let link = install.dir.join("Hadron.lnk");
        install.shortcut(&link).unwrap();
        let bytes = std::fs::read(&link).unwrap();
        let wide = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        let name = wide(LAUNCHER);
        assert!(
            bytes.windows(name.len()).any(|w| w == name),
            "vise Hadron.exe"
        );
    }

    /// La dernière partie : la plus récente des vraies, jamais un fichier illisible.
    #[test]
    fn the_last_game_is_the_newest_real_one() {
        let install = installed("parties");
        assert_eq!(install.last_game(), None);
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rom/cra-usa.sav");
        let Ok(real) = std::fs::read(real) else {
            eprintln!("sauvegarde absente : test ignoré.");
            return;
        };
        let put = |slot: usize, bytes: &[u8], age: u64| {
            let path = install.saves_dir().join(format!("partie{slot}.sav"));
            std::fs::write(&path, bytes).unwrap();
            let at = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(at).unwrap();
        };
        let last = || install.last_game().map(|game| game.slot);
        put(2, b"abc", 0);
        assert_eq!(last(), None);
        put(1, &real, 100);
        put(3, &real, 50);
        assert_eq!(last(), Some(3));
        put(1, &real, 10);
        assert_eq!(last(), Some(1));
        assert!(install.last_game().unwrap().day >= 1);
    }

    #[test]
    fn we_always_install_in_our_own_folder() {
        let games = Path::new("Jeux");
        assert_eq!(install_dir(games), games.join("Hadron"));
        assert_eq!(install_dir(&games.join("hadron")), games.join("hadron"));
    }
}
