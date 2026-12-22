//! Le paquet d'une version de Hadron (`hadron-1.0.hadron`) : nos programmes compressés, leurs
//! nouveautés, et une signature. Le même fichier sert à installer, mettre à jour, réparer et
//! revenir en arrière.
//!
//! Image : un colis scellé à la cire. Le cachet (la signature) couvre tout le contenu ; un seul
//! octet changé le brise. On vérifie le cachet avant d'ouvrir, et seul le développeur a le sceau
//! (la clé privée, hors du dépôt).
//!
//! Le fichier, dans l'ordre : [`MAGIC`] (8 octets), la signature Ed25519 (64), puis ce qu'elle
//! couvre : la taille de l'étiquette (u32, petit-boutiste), l'étiquette (TOML), les fichiers mis
//! bout à bout et compressés (deflate).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, bail, ensure};
use ed25519_compact::{PublicKey, SecretKey, Signature};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 8] = b"HADRONP1";
/// La fin d'un installateur : le paquet collé derrière le launcher, sa taille (u64), cette marque.
const TAIL: &[u8; 8] = b"HADRONFN";
/// L'extension des paquets.
pub const EXTENSION: &str = "hadron";

/// Le launcher et le jeu, tels qu'ils s'appellent une fois installés.
pub const LAUNCHER: &str = "Hadron.exe";
pub const GAME: &str = "hadron-client.exe";

/// Un paquet entier ne dépasse pas cette taille, compressé ou non (≈ 10 et 40 Mo aujourd'hui).
const MOST: u64 = 512 << 20;

/// Un numéro de version : `1.10` vient après `1.9`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(Vec<u32>);

impl TryFrom<String> for Version {
    type Error = anyhow::Error;

    fn try_from(text: String) -> anyhow::Result<Self> {
        let parts = text.split('.').map(|p| p.parse::<u32>());
        let parts = parts.collect::<Result<Vec<_>, _>>();
        Ok(Self(parts.with_context(|| {
            format!("« {text} » : version attendue (1.0)")
        })?))
    }
}

impl From<Version> for String {
    fn from(v: Version) -> String {
        v.to_string()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts: Vec<String> = self.0.iter().map(u32::to_string).collect();
        f.write_str(&parts.join("."))
    }
}

/// L'étiquette du colis.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Label {
    pub version: Version,
    files: Vec<(String, u64)>,
    /// Les nouveautés, par code de langue (`fr` → une ligne par nouveauté).
    pub news: BTreeMap<String, Vec<String>>,
}

/// Un paquet dont le cachet est bon.
#[derive(Clone, Debug)]
pub struct Package {
    pub label: Label,
    /// Le fichier entier, pour le garder tel quel.
    pub bytes: Vec<u8>,
    /// Où commencent les fichiers compressés.
    payload: usize,
}

/// La clé publique du développeur : elle vérifie, elle ne signe pas.
pub fn public_key() -> anyhow::Result<PublicKey> {
    let text = include_str!("../assets/cle-publique.txt");
    PublicKey::from_slice(&from_hex(text)?).map_err(|e| anyhow::anyhow!("clé publique : {e}"))
}

pub fn from_hex(text: &str) -> anyhow::Result<Vec<u8>> {
    let text = text.trim();
    ensure!(
        text.is_ascii() && text.len().is_multiple_of(2),
        "hexadécimal attendu"
    );
    (0..text.len() / 2)
        .map(|k| u8::from_str_radix(&text[2 * k..2 * k + 2], 16).context("hexadécimal attendu"))
        .collect()
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Package {
    /// Lit et vérifie un paquet : la signature d'abord, le contenu ensuite.
    pub fn open(bytes: Vec<u8>, key: &PublicKey) -> anyhow::Result<Self> {
        ensure!(
            bytes.len() > 76 && &bytes[..8] == MAGIC,
            "pas un paquet de Hadron"
        );
        let signature = Signature::from_slice(&bytes[8..72]).map_err(anyhow::Error::from)?;
        ensure!(
            key.verify(&bytes[72..], &signature).is_ok(),
            "signature fausse : fichier abîmé ou modifié"
        );
        let size = u32::from_le_bytes([bytes[72], bytes[73], bytes[74], bytes[75]]) as usize;
        let payload = 76 + size;
        let label = bytes.get(76..payload).context("étiquette coupée")?;
        let label: Label = toml::from_str(std::str::from_utf8(label)?)?;
        // Jamais un autre nom, même signé : un paquet n'écrit que nos deux programmes.
        for (name, _) in &label.files {
            ensure!(
                [LAUNCHER, GAME].contains(&name.as_str()),
                "{name} : inattendu"
            );
        }
        let total = label.files.iter().try_fold(0u64, |n, f| n.checked_add(f.1));
        ensure!(total.is_some_and(|n| n <= MOST), "paquet trop gros");
        Ok(Self {
            label,
            bytes,
            payload,
        })
    }

    pub fn read(path: &Path, key: &PublicKey) -> anyhow::Result<Self> {
        let size = std::fs::metadata(path)?.len();
        ensure!(size <= MOST, "paquet trop gros");
        Self::open(std::fs::read(path)?, key)
    }

    /// Le paquet collé à la fin de l'installateur `exe` (`None` : le launcher seul).
    pub fn attached(exe: &Path, key: &PublicKey) -> anyhow::Result<Option<Self>> {
        use std::io::{Seek, SeekFrom};
        let mut file = std::fs::File::open(exe)?;
        let end = file.metadata()?.len();
        if end < 16 {
            return Ok(None);
        }
        let mut tail = [0; 16];
        file.seek(SeekFrom::Start(end - 16))?;
        file.read_exact(&mut tail)?;
        let (size, mark) = tail.split_at(8);
        if mark != TAIL {
            return Ok(None);
        }
        let size = u64::from_le_bytes(size.try_into()?);
        ensure!(size <= MOST && size <= end - 16, "installateur coupé");
        file.seek(SeekFrom::Start(end - 16 - size))?;
        let mut bytes = Vec::new();
        file.take(size).read_to_end(&mut bytes)?;
        Self::open(bytes, key).map(Some)
    }

    /// Les programmes du colis : (nom, contenu).
    pub fn files(&self) -> anyhow::Result<Vec<(&str, Vec<u8>)>> {
        let mut data = DeflateDecoder::new(&self.bytes[self.payload..]);
        let mut files = Vec::new();
        for (name, size) in &self.label.files {
            let mut content = Vec::new();
            // (`take` : jamais plus que l'étiquette ne l'annonce.)
            data.by_ref().take(*size).read_to_end(&mut content)?;
            ensure!(content.len() as u64 == *size, "{name} : coupé");
            files.push((name.as_str(), content));
        }
        Ok(files)
    }
}

/// Emballe et signe `files` (l'atelier, `bin/release.rs`).
pub fn build(
    version: Version,
    news: BTreeMap<String, Vec<String>>,
    files: &[(&str, Vec<u8>)],
    key: &SecretKey,
) -> anyhow::Result<Vec<u8>> {
    let sizes = files.iter().map(|(n, c)| (n.to_string(), c.len() as u64));
    let label = toml::to_string(&Label {
        version,
        files: sizes.collect(),
        news,
    })?;
    let mut signed = u32::try_from(label.len())?.to_le_bytes().to_vec();
    signed.extend(label.as_bytes());
    let mut pack = DeflateEncoder::new(signed, Compression::best());
    for (_, content) in files {
        pack.write_all(content)?;
    }
    let signed = pack.finish()?;
    let mut bytes = MAGIC.to_vec();
    bytes.extend(key.sign(&signed, None).as_ref());
    bytes.extend(signed);
    Ok(bytes)
}

/// L'installateur : le launcher, puis le paquet collé derrière (Windows ignore ce qui suit un
/// programme).
pub fn attach(mut launcher: Vec<u8>, package: &[u8]) -> Vec<u8> {
    launcher.extend(package);
    launcher.extend((package.len() as u64).to_le_bytes());
    launcher.extend(TAIL);
    launcher
}

/// Le plus récent des paquets valides de `dirs` (leurs fichiers directs), plus neuf que `than`.
pub fn newest(
    dirs: &[std::path::PathBuf],
    than: Option<&Version>,
    key: &PublicKey,
) -> Option<Package> {
    dirs.iter()
        .flat_map(|dir| crate::roms::files_with_extension(dir, EXTENSION, 0))
        .filter_map(|path| Package::read(&path, key).ok())
        .filter(|p| than.is_none_or(|v| p.label.version > *v))
        .max_by(|a, b| a.label.version.cmp(&b.label.version))
}

/// Lit une clé privée écrite en hexadécimal.
pub fn secret_key(text: &str) -> anyhow::Result<SecretKey> {
    match SecretKey::from_slice(&from_hex(text)?) {
        Ok(key) => Ok(key),
        Err(e) => bail!("clé privée : {e}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_dir;
    use ed25519_compact::KeyPair;

    pub fn sample(version: &str, key: &KeyPair) -> Vec<u8> {
        let news = BTreeMap::from([("fr".to_owned(), vec![format!("La {version}")])]);
        let files = [
            (LAUNCHER, format!("launcher {version}").into_bytes()),
            (GAME, format!("jeu {version}").into_bytes()),
        ];
        let version = Version::try_from(version.to_owned()).unwrap();
        build(version, news, &files, &key.sk).unwrap()
    }

    #[test]
    fn a_package_reads_back_and_any_changed_byte_breaks_it() {
        let key = KeyPair::generate();
        let bytes = sample("1.10", &key);
        let package = Package::open(bytes.clone(), &key.pk).unwrap();
        assert_eq!(package.label.version.to_string(), "1.10");
        assert_eq!(package.label.news["fr"], ["La 1.10"]);
        let files = package.files().unwrap();
        assert_eq!(files[1], (GAME, b"jeu 1.10".to_vec()));
        for k in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[k] ^= 1;
            assert!(Package::open(bad, &key.pk).is_err(), "octet {k}");
        }
        assert!(Package::open(bytes[..bytes.len() - 1].to_vec(), &key.pk).is_err());
        assert!(Package::open(bytes, &KeyPair::generate().pk).is_err());
    }

    /// Un nom qui sort du dossier est refusé, même bien signé.
    #[test]
    fn only_our_two_programs_are_allowed() {
        let key = KeyPair::generate();
        let version = Version::try_from("1.0".to_owned()).unwrap();
        let files = [("../ailleurs.exe", vec![1])];
        let bytes = build(version, BTreeMap::new(), &files, &key.sk).unwrap();
        assert!(Package::open(bytes, &key.pk).is_err());
    }

    #[test]
    fn the_installer_carries_its_package() {
        let key = KeyPair::generate();
        let exe = test_dir("installateur").join("Hadron-1.0.exe");
        std::fs::write(&exe, b"un launcher seul, sans rien derriere").unwrap();
        assert!(Package::attached(&exe, &key.pk).unwrap().is_none());
        let bytes = attach(b"launcher".to_vec(), &sample("1.0", &key));
        std::fs::write(&exe, bytes).unwrap();
        let package = Package::attached(&exe, &key.pk).unwrap().unwrap();
        assert_eq!(package.label.version.to_string(), "1.0");
    }

    /// 1.10 est plus neuve que 1.9 ; un paquet abîmé ou d'une autre clé ne compte pas.
    #[test]
    fn the_newest_valid_package_is_offered() {
        let (key, other) = (KeyPair::generate(), KeyPair::generate());
        let dir = test_dir("plus_recent");
        for (name, bytes) in [
            ("a.hadron", sample("1.9", &key)),
            ("b.hadron", sample("1.10", &key)),
            ("c.hadron", sample("2.0", &other)),
            ("d.hadron", b"HADRONP1 rien".to_vec()),
        ] {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let v = |t: &str| Version::try_from(t.to_owned()).unwrap();
        let best = newest(std::slice::from_ref(&dir), Some(&v("1.0")), &key.pk).unwrap();
        assert_eq!(best.label.version, v("1.10"));
        assert!(newest(&[dir], Some(&v("1.10")), &key.pk).is_none());
    }

    #[test]
    fn the_public_key_of_the_repository_is_valid() {
        public_key().unwrap();
    }
}
