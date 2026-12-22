//! L'atelier du développeur : compile, emballe et signe une version de Hadron.
//!
//! ```bash
//! cargo run -p hadron-launcher --bin release -- 1.0      # out/livraison/Hadron-1.0.exe et hadron-1.0.hadron
//! cargo run -p hadron-launcher --bin release -- --new-key  # une seule fois : le sceau
//! cargo run -p hadron-launcher --bin release -- --licences # refait seulement assets/licences.txt
//! ```
//!
//! Avec `--publish` (`release -- 1.0 --publish`) : la version part aussi sur le dépôt public des
//! versions ([`online::REPOSITORY`]), par `gh` ; les launchers la proposent dès leur ouverture.
//!
//! `Hadron-1.0.exe` s'envoie à qui n'a pas encore le jeu, `hadron-1.0.hadron` à qui l'a déjà.
//! Les nouveautés se lisent dans `crates/hadron-launcher/notes/<version>.toml` (`fr = ["…"]`, `en =`…).
//!
//! La clé privée vit hors du dépôt (`~/.hadron/cle-de-signature.txt`). **Perdue, plus aucune mise à
//! jour ne serait acceptée** par les launchers déjà installés ; divulguée, n'importe qui pourrait en
//! signer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail, ensure};
use ed25519_compact::KeyPair;
use hadron_launcher::online::{self, LATEST, Latest, PACKAGE};
use hadron_launcher::package::{self, GAME, LAUNCHER, Package, Version};

fn main() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    // `canonicalize` ajoute `\\?\` devant le chemin : `rust_flags` ne le reconnaîtrait plus.
    let root = root.display().to_string();
    let root = PathBuf::from(root.trim_start_matches(r"\\?\"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--new-key"] => new_key(),
        ["--licences"] => write_licences(&root),
        [version] if !version.starts_with('-') => {
            release(&root, Version::try_from(version.to_owned())?).map(|_| ())
        }
        [version, "--publish"] if !version.starts_with('-') => {
            let version = Version::try_from(version.to_owned())?;
            publish(&version, &release(&root, version.clone())?)
        }
        _ => bail!(
            "attendu : une version (1.0), suivie ou non de --publish, --new-key ou --licences"
        ),
    }
}

fn key_path() -> anyhow::Result<PathBuf> {
    let home = dirs::home_dir().context("dossier de l'utilisateur")?;
    Ok(home.join(".hadron").join("cle-de-signature.txt"))
}

fn new_key() -> anyhow::Result<()> {
    use std::io::Write;
    let path = key_path()?;
    std::fs::create_dir_all(path.parent().context("dossier de la clé")?)?;
    let key = KeyPair::generate();
    // `create_new` : jamais par-dessus une clé qui existe.
    let mut file = std::fs::File::create_new(&path)
        .with_context(|| format!("{} : clé déjà là, laissée intacte", path.display()))?;
    file.write_all(package::to_hex(key.sk.as_ref()).as_bytes())?;
    let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/cle-publique.txt");
    std::fs::write(&public, package::to_hex(key.pk.as_ref()) + "\n")?;
    println!("clé privée  : {} (à sauvegarder ailleurs)", path.display());
    println!("clé publique : {}", public.display());
    Ok(())
}

/// Fabrique la version ; rend ses fichiers à publier.
fn release(root: &Path, version: Version) -> anyhow::Result<[PathBuf; 3]> {
    let secret = key_path()?;
    let secret = std::fs::read_to_string(&secret)
        .with_context(|| format!("{} : clé absente", secret.display()))?;
    let secret = package::secret_key(&secret)?;
    let notes = root.join(format!("crates/hadron-launcher/notes/{version}.toml"));
    let notes = std::fs::read_to_string(&notes)
        .with_context(|| format!("{} : nouveautés absentes", notes.display()))?;
    let notes: BTreeMap<String, Vec<String>> = toml::from_str(&notes)?;

    write_licences(root)?;
    // Un dossier de compilation à part : ces options ne refont pas celui de tous les jours.
    let target = root.join("target/livraison");
    let packages: [&[&str]; 2] = [
        &["-p", "hadron-client", "--no-default-features"],
        &["-p", "hadron-launcher", "--bin", "hadron-launcher"],
    ];
    for package in packages {
        let done = Command::new("cargo")
            .current_dir(root)
            .args(["build", "--release", "--locked", "--target-dir"])
            .arg(&target)
            .args(package)
            .env("CARGO_ENCODED_RUSTFLAGS", rust_flags(root)?)
            .status()?;
        ensure!(done.success(), "compilation ratée");
    }
    let read = |name: &str| {
        let path = target.join("release").join(name);
        let content = std::fs::read(&path).with_context(|| format!("{}", path.display()))?;
        no_private_path(root, name, &content)?;
        anyhow::Ok(content)
    };
    let (launcher, game) = (read("hadron-launcher.exe")?, read("hadron-client.exe")?);
    let files = [(LAUNCHER, launcher.clone()), (GAME, game)];
    let bytes = package::build(version.clone(), notes.clone(), &files, &secret)?;
    // Relu comme le ferait un launcher, avec la clé publique du dépôt.
    Package::open(bytes.clone(), &package::public_key()?)
        .context("la clé privée ne va pas avec la clé publique du dépôt")?
        .files()?;

    let out = root.join("out/livraison");
    std::fs::create_dir_all(&out)?;
    let update = out.join(format!("hadron-{version}.{}", package::EXTENSION));
    let installer = out.join(format!("Hadron-{version}.exe"));
    std::fs::write(&update, &bytes)?;
    std::fs::write(&installer, package::attach(launcher, &bytes))?;
    // Ce que lisent les launchers en ligne : l'affichette, et le même paquet sous un nom fixe.
    let online = out.join("en-ligne");
    std::fs::create_dir_all(&online)?;
    let latest = Latest {
        version,
        size: bytes.len() as u64,
        news: notes,
    };
    let sign = online.join(LATEST);
    std::fs::write(&sign, toml::to_string(&latest)?)?;
    let package = online.join(PACKAGE);
    std::fs::write(&package, &bytes)?;
    for path in [&installer, &update] {
        let size = std::fs::metadata(path)?.len() as f64 / 1e6;
        println!("{} ({size:.1} Mo)", path.display());
    }
    Ok([installer, package, sign])
}

/// Écrit `assets/licences.txt`, que le launcher embarque : la licence de Hadron, puis celles de
/// toutes les bibliothèques compilées dans nos deux programmes, lues dans leurs sources.
fn write_licences(root: &Path) -> anyhow::Result<()> {
    let assets = root.join("crates/hadron-launcher/assets");
    let mut crates = BTreeSet::new();
    let programs: [&[&str]; 2] = [
        &["-p", "hadron-client", "--no-default-features"],
        &["-p", "hadron-launcher"],
    ];
    for program in programs {
        let tree = Command::new("cargo")
            .current_dir(root)
            .args(["tree", "--locked", "-e", "normal", "--prefix", "none"])
            .args(["--target", "x86_64-pc-windows-msvc", "-f", "{p}|{l}"])
            .args(program)
            .output()?;
        ensure!(tree.status.success(), "cargo tree raté");
        for line in String::from_utf8(tree.stdout)?.lines() {
            // « nom v1.2.3 (proc-macro)|MIT OR Apache-2.0 (*) »
            let (package, licence) = line.split_once('|').context("ligne de cargo tree")?;
            let mut words = package.split(' ');
            let name = words.next().context("nom")?;
            let version = words.next().context("version")?.trim_start_matches('v');
            if !name.starts_with("hadron-") {
                let licence = licence.trim_end_matches(" (*)").to_owned();
                crates.insert((format!("{name}-{version}"), licence));
            }
        }
    }
    let home = match std::env::var_os("CARGO_HOME") {
        Some(home) => PathBuf::from(home),
        None => (dirs::home_dir().context("dossier de l'utilisateur")?).join(".cargo"),
    };
    let sources = std::fs::read_dir(home.join("registry/src"))?;
    let sources: Vec<PathBuf> = sources
        .map(|e| Ok(e?.path()))
        .collect::<anyhow::Result<_>>()?;

    let mut list = String::new();
    // Chaque texte une seule fois, avec les bibliothèques qui le portent.
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, licence) in crates {
        let dir = sources.iter().map(|s| s.join(&name)).find(|d| d.is_dir());
        let dir = dir.with_context(|| format!("{name} : sources absentes"))?;
        let manifest: toml::Table =
            toml::from_str(&std::fs::read_to_string(dir.join("Cargo.toml"))?)?;
        let authors = manifest["package"].get("authors").map(|a| a.to_string());
        list += &format!("{name} | {licence} | {}\n", authors.unwrap_or_default());
        let mut found = false;
        // (`fonts` : les polices d'`epaint_default_fonts`, si un jour nous les livrons.)
        for folder in [dir.clone(), dir.join("fonts")] {
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry?.path();
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let file = file.to_lowercase();
                let named = ["license", "licence", "copying", "notice", "ofl", "ufl"]
                    .iter()
                    .any(|word| file.starts_with(word));
                // Un choix « ou GPL » : nous prenons l'autre.
                if named && !file.contains("gpl") && path.is_file() {
                    let text = std::fs::read_to_string(&path)?.replace("\r\n", "\n");
                    texts
                        .entry(text.trim().to_owned())
                        .or_default()
                        .push(name.clone());
                    found = true;
                }
            }
        }
        // Sans texte dans ses sources : celui, commun, de la fin du fichier.
        ensure!(
            found || licence.contains("MIT") || licence.contains("Apache-2.0"),
            "{name} : texte de la licence {licence} introuvable"
        );
    }
    let rule = "=".repeat(80);
    let mut out = format!(
        "Hadron is free software: you can redistribute it and/or modify it under the terms of the\n\
         GNU General Public License, version 3 or (at your option) any later version. It comes with\n\
         ABSOLUTELY NO WARRANTY. Source code: https://github.com/{}\n\n\
         Parts of it are derived from melonDS (GPL v3 or later, https://melonds.kuribo64.net).\n\
         It contains the libraries below, the Rust standard library (MIT OR Apache-2.0) and the\n\
         Barlow fonts (SIL Open Font License). A library whose text is not here uses the common\n\
         MIT or Apache-2.0 text, with the authors given in the list.\n\n{list}",
        online::REPOSITORY
    );
    let own = [
        ("Hadron", root.join("LICENSE")),
        ("Barlow", assets.join("OFL.txt")),
    ];
    for (name, path) in own {
        let text = std::fs::read_to_string(path)?.replace("\r\n", "\n");
        out += &format!("\n{rule}\n{name}\n{rule}\n\n{}\n", text.trim_end());
    }
    out += &format!("\n{rule}\nThe common MIT text\n{rule}\n\n{MIT}\n");
    for (text, names) in texts {
        out += &format!("\n{rule}\n{}\n{rule}\n\n{text}\n", names.join(", "));
    }
    let path = assets.join("licences.txt");
    std::fs::write(&path, &out)?;
    println!("{} ({} Ko)", path.display(), out.len() / 1000);
    Ok(())
}

const MIT: &str = "\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the \"Software\"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES
OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";

/// Publie `files` comme la version `version` du dépôt des versions.
fn publish(version: &Version, files: &[PathBuf]) -> anyhow::Result<()> {
    let done = Command::new("gh")
        .args(["release", "create", &format!("v{version}")])
        .args(files)
        .args(["--repo", online::REPOSITORY, "--title"])
        .arg(format!("Hadron {version}"))
        .args(["--notes", "Windows 10, 11."])
        .status()
        .context("gh")?;
    ensure!(done.success(), "publication ratée");
    Ok(())
}

/// Les options d'un programme à emporter : sans les chemins de ce PC (messages d'erreur, symboles),
/// sans rien à installer à côté.
fn rust_flags(root: &Path) -> anyhow::Result<String> {
    let home = dirs::home_dir().context("dossier de l'utilisateur")?;
    let flags = [
        format!("--remap-path-prefix={}=hadron", root.display()),
        format!("--remap-path-prefix={}=dep", home.display()),
        "-Clink-arg=/PDBALTPATH:%_PDB%".to_owned(),
        // La bibliothèque de Visual C++ dans le programme : elle manque sur certains PC.
        "-Ctarget-feature=+crt-static".to_owned(),
    ];
    Ok(flags.join("\x1f"))
}

/// Refuse un programme qui porte encore le dossier de l'utilisateur ou celui du projet. (Son nom
/// seul y est : c'est aussi celui du dépôt des versions.)
fn no_private_path(root: &Path, name: &str, content: &[u8]) -> anyhow::Result<()> {
    let user = dirs::home_dir().and_then(|h| Some(h.file_name()?.to_string_lossy().into_owned()));
    let user = user.context("nom de l'utilisateur")?;
    for word in [
        format!(r"Users\{user}"),
        format!("Users/{user}"),
        root.display().to_string(),
        root.display().to_string().replace('\\', "/"),
    ] {
        let wide: Vec<u8> = word.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for needle in [word.as_bytes(), &wide] {
            let at = content.windows(needle.len()).position(|w| w == needle);
            if let Some(at) = at {
                let around = &content[at.saturating_sub(40)..(at + 80).min(content.len())];
                bail!(
                    "{name} contient « {word} » : {:?}",
                    String::from_utf8_lossy(around)
                );
            }
        }
    }
    Ok(())
}
