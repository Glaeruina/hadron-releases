//! Les mises à jour en ligne : la dernière version publiée sur GitHub, demandée à l'ouverture du
//! launcher.
//!
//! Image : la vitrine de l'éditeur. Une affichette (`latest.toml`, quelques lignes) dit le numéro de
//! la dernière version ; on ne prend le colis (`hadron.hadron`) que si on le veut, et son cachet est
//! vérifié comme celui d'un colis reçu en main propre ([`crate::package`]) : une affichette menteuse
//! ne peut rien faire installer.
//!
//! Les téléchargements passent par `curl.exe`, livré avec Windows 10 et 11 : ni bibliothèque de
//! réseau ni certificats à embarquer.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};

use crate::package::Version;

/// Le dépôt public : le code et les versions, jamais rien du jeu (ADR-0018).
pub const REPOSITORY: &str = "Glaeruina/hadron-releases";
/// L'affichette et le colis, dans chaque version publiée.
pub const LATEST: &str = "latest.toml";
pub const PACKAGE: &str = "hadron.hadron";

/// L'adresse des fichiers de la dernière version publiée.
pub fn releases() -> String {
    format!("https://github.com/{REPOSITORY}/releases/latest/download")
}

/// L'affichette : ce que dit la dernière version publiée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Latest {
    pub version: Version,
    /// La taille du colis, en octets.
    pub size: u64,
    pub news: BTreeMap<String, Vec<String>>,
}

/// `curl` vers `url` : HTTPS seulement (et les fichiers locaux des tests), redirections comprises.
fn curl(url: &str) -> Command {
    // Celui de Windows, par son chemin : jamais un `curl.exe` posé à côté du launcher.
    let system = std::env::var_os("SystemRoot").map(|root| Path::new(&root).join("System32"));
    let program = system.filter(|_| cfg!(windows));
    let program = program.map_or("curl".into(), |system| system.join("curl.exe"));
    let mut curl = Command::new(program);
    curl.args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https,file", "--proto-redir", "=https"])
        .args(["--connect-timeout", "10"])
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    crate::install::hide_console(&mut curl);
    curl.arg(url);
    curl
}

/// Lit l'affichette sous l'adresse `base`.
pub fn latest(base: &str) -> anyhow::Result<Latest> {
    let mut curl = curl(&format!("{base}/{LATEST}"));
    let done = curl.args(["--max-time", "20"]).output().context("curl")?;
    let said = String::from_utf8_lossy(&done.stderr);
    ensure!(done.status.success(), "{}", said.trim());
    ensure!(done.stdout.len() < 64 << 10, "affichette trop longue");
    Ok(toml::from_str(std::str::from_utf8(&done.stdout)?)?)
}

/// Télécharge le colis de `latest` dans `to` ; `progress` reçoit l'avancement, de 0 à 1.
pub fn download(
    base: &str,
    latest: &Latest,
    to: &Path,
    progress: impl Fn(f32),
) -> anyhow::Result<()> {
    let mut curl = curl(&format!("{base}/{PACKAGE}"));
    // (Un colis bloqué plus d'une demi-minute : abandonné.)
    curl.args(["--speed-limit", "1", "--speed-time", "30", "--output"])
        .arg(to);
    let mut run = curl.stdout(Stdio::null()).spawn().context("curl")?;
    while run.try_wait()?.is_none() {
        let size = std::fs::metadata(to).map_or(0, |m| m.len());
        progress((size as f32 / latest.size.max(1) as f32).min(1.0));
        std::thread::sleep(Duration::from_millis(60));
    }
    let done = run.wait_with_output()?;
    let said = String::from_utf8_lossy(&done.stderr);
    ensure!(done.status.success(), "{}", said.trim());
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_dir;

    /// Une fausse page de versions dans un dossier ; rend son adresse.
    pub fn publish(dir: &Path, version: &str, package: &[u8]) -> String {
        let latest = Latest {
            version: Version::try_from(version.to_owned()).unwrap(),
            size: package.len() as u64,
            news: BTreeMap::from([("fr".to_owned(), vec![format!("La {version}")])]),
        };
        std::fs::write(dir.join(LATEST), toml::to_string(&latest).unwrap()).unwrap();
        std::fs::write(dir.join(PACKAGE), package).unwrap();
        let path = dir.canonicalize().unwrap().display().to_string();
        let path = path.trim_start_matches(r"\\?\").replace('\\', "/");
        format!("file:///{path}")
    }

    #[test]
    fn the_latest_version_is_read_and_downloaded() {
        let dir = test_dir("en_ligne");
        let base = publish(&dir, "1.4", b"le colis");
        let latest = latest(&base).unwrap();
        assert_eq!(latest.version.to_string(), "1.4");
        let to = dir.join("recu.part");
        download(&base, &latest, &to, |_| ()).unwrap();
        assert_eq!(std::fs::read(to).unwrap(), b"le colis");
    }

    /// Rien en ligne : une erreur dite, pas un blocage.
    #[test]
    fn an_absent_page_is_an_error() {
        let dir = test_dir("rien_en_ligne");
        let base = publish(&dir, "1.4", b"");
        assert!(latest(&format!("{base}/ailleurs")).is_err());
    }
}
