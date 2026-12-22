//! La copie du jeu que possède le joueur : la reconnaître, la chercher, la copier.
//!
//! Image : le vestiaire d'un club. On ne laisse entrer que les deux cartes connues, vérifiées à la
//! loupe (leur empreinte SHA-1) ; une carte qui leur ressemble ne suffit pas.
//!
//! Rien du jeu n'est ici : deux empreintes et deux tailles.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use sha1::{Digest, Sha1};

/// Une version du jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// Obligatoire : le jeu lui-même (l'anglais).
    Usa,
    /// Facultative : le français, l'allemand, l'espagnol, l'italien.
    Europe,
}

impl Region {
    pub const ALL: [Region; 2] = [Region::Usa, Region::Europe];

    /// La taille exacte du fichier.
    fn size(self) -> u64 {
        match self {
            Region::Usa => 64 << 20,
            Region::Europe => 128 << 20,
        }
    }

    /// L'empreinte SHA-1 du fichier (USA : `docs/re/rom-identity.md` ; Europe : la copie dont le
    /// jeu a été vérifié, EXP-076).
    fn sha1(self) -> [u8; 20] {
        match self {
            Region::Usa => [
                0xe0, 0x31, 0xbd, 0x88, 0x19, 0xe6, 0x46, 0x35, 0x44, 0x68, 0xda, 0x1d, 0x77, 0x8f,
                0xac, 0x3e, 0x33, 0x5e, 0x3d, 0x04,
            ],
            Region::Europe => [
                0x82, 0x90, 0xfc, 0xe8, 0x25, 0x7c, 0xb1, 0x70, 0x59, 0x77, 0x7e, 0x53, 0x39, 0x87,
                0xe7, 0xbb, 0xea, 0xdd, 0xce, 0xea,
            ],
        }
    }

    /// Son nom dans le dossier du jeu : ceux que le client attend côte à côte.
    pub fn file_name(self) -> &'static str {
        match self {
            Region::Usa => "cra-usa.nds",
            Region::Europe => "cra-europe.nds",
        }
    }
}

/// Lit `path` jusqu'au bout, donne chaque morceau à `each`, et rend son empreinte.
fn read_through(
    path: &Path,
    mut each: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> std::io::Result<[u8; 20]> {
    let mut file = File::open(path)?;
    let mut hash = Sha1::new();
    let mut piece = vec![0; 1 << 20];
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(hash.finalize().into()),
            n => {
                hash.update(&piece[..n]);
                each(&piece[..n])?;
            }
        }
    }
}

/// La version du jeu que contient `path`, ou `None` si ce n'est aucune des deux.
pub fn identify(path: &Path) -> std::io::Result<Option<Region>> {
    let size = std::fs::metadata(path)?.len();
    // La taille d'abord : on ne lit en entier que ce qui a une chance.
    let Some(region) = Region::ALL.into_iter().find(|r| r.size() == size) else {
        return Ok(None);
    };
    let sha1 = read_through(path, |_| Ok(()))?;
    Ok((sha1 == region.sha1()).then_some(region))
}

/// Copie la ROM `from` dans `to`, en la vérifiant au passage ; `progress` reçoit le nombre d'octets
/// de chaque morceau. `to` n'apparaît que complet et juste.
pub fn copy(
    from: &Path,
    to: &Path,
    region: Region,
    mut progress: impl FnMut(u64),
) -> anyhow::Result<()> {
    // Réinstaller avec la ROM déjà en place : rien à copier.
    let same = to.exists() && from.canonicalize()? == to.canonicalize()?;
    let part = to.with_extension("nds.part");
    let copied = (|| {
        let mut out = if same {
            None
        } else {
            Some(File::create(&part)?)
        };
        let sha1 = read_through(from, |piece| {
            progress(piece.len() as u64);
            out.as_mut().map_or(Ok(()), |out| out.write_all(piece))
        })?;
        if let Some(out) = out {
            out.sync_all()?;
        }
        std::io::Result::Ok(sha1)
    })();
    let result = copied
        .with_context(|| format!("{} → {}", from.display(), to.display()))
        .and_then(|sha1| {
            ensure!(
                sha1 == region.sha1(),
                "{} : fichier inattendu",
                from.display()
            );
            if !same {
                std::fs::rename(&part, to).with_context(|| format!("{}", to.display()))?;
            }
            Ok(())
        });
    if result.is_err() {
        // (Sans importance si le morceau n'existe pas.)
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// La taille totale à copier, pour la jauge.
pub fn total_size(regions: impl IntoIterator<Item = Region>) -> u64 {
    regions.into_iter().map(Region::size).sum()
}

/// Les fichiers d'extension `ext` sous `dir`, jusqu'à `depth` dossiers plus bas. Les dossiers
/// illisibles et les liens sont sautés.
pub fn files_with_extension(dir: &Path, ext: &str, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![(dir.to_owned(), depth)];
    while let Some((dir, depth)) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
                continue;
            };
            if kind.is_dir() && depth > 0 {
                todo.push((path, depth - 1));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            {
                found.push(path);
            }
        }
    }
    found
}

/// Cherche les deux versions dans `dirs` ; `found` les reçoit au fil de l'eau, une fois chacune.
pub fn search(dirs: &[PathBuf], mut found: impl FnMut(Region, PathBuf)) {
    let mut left = Region::ALL.to_vec();
    for dir in dirs {
        for path in files_with_extension(dir, "nds", 3) {
            if left.is_empty() {
                return;
            }
            if let Ok(Some(region)) = identify(&path)
                && left.contains(&region)
            {
                left.retain(|&r| r != region);
                found(region, path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir;

    /// Un fichier de la bonne taille mais au mauvais contenu, ou trop court : refusé partout, et la
    /// copie ne laisse rien derrière elle.
    #[test]
    fn a_look_alike_is_refused_and_leaves_nothing() {
        let dir = test_dir("sosie");
        let fake = dir.join("faux.nds");
        File::create(&fake).unwrap().set_len(64 << 20).unwrap();
        assert_eq!(identify(&fake).unwrap(), None);
        let short = dir.join("court.nds");
        std::fs::write(&short, b"trop court").unwrap();
        assert_eq!(identify(&short).unwrap(), None);
        let to = dir.join("copie.nds");
        assert!(copy(&fake, &to, Region::Usa, |_| ()).is_err());
        assert!(!to.exists() && !to.with_extension("nds.part").exists());
        search(&[dir], |r, p| panic!("trouvé {r:?} dans {}", p.display()));
    }

    /// Les vraies ROM du dépôt, si elles sont là : reconnues, trouvées, copiées.
    #[test]
    fn the_real_games_are_found_and_copied() {
        let roms = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rom");
        if !roms.join("cra-usa.nds").is_file() {
            eprintln!("ROM absente : test ignoré.");
            return;
        }
        let mut found = Vec::new();
        search(&[roms], |r, p| found.push((r, p)));
        let usa = found.iter().find(|(r, _)| *r == Region::Usa);
        let (_, from) = usa.expect("la ROM USA");
        let to = test_dir("copie").join("cra-usa.nds");
        let mut bytes = 0;
        copy(from, &to, Region::Usa, |n| bytes += n).unwrap();
        assert_eq!(bytes, total_size([Region::Usa]));
        assert_eq!(identify(&to).unwrap(), Some(Region::Usa));
        // Sur elle-même : vérifiée, laissée en place.
        copy(&to, &to, Region::Usa, |_| ()).unwrap();
        assert_eq!(identify(&to).unwrap(), Some(Region::Usa));
    }
}
