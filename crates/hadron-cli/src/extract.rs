//! `hadron extract` : écrit toute la ROM dans un dossier, rangée comme le fait
//! `ndstool -x`, pour pouvoir comparer les deux extractions octet pour octet.
//!
//! ```text
//! dossier/
//!   header.bin  arm9.bin  arm7.bin  y9.bin  y7.bin  banner.bin
//!   overlay/overlay_NNNN.bin
//!   data/<chemin dans la ROM>
//! ```

use std::fs;
use std::path::Path;

use anyhow::{Context, bail};
use hadron_rom::Rom;

/// Extrait tout dans `out` ; rend le nombre de fichiers écrits.
pub fn extract_all(rom: &Rom, out: &Path) -> anyhow::Result<usize> {
    let mut count = 0;

    // Une petite fonction locale (une *closure*) qui écrit un fichier, crée ses
    // dossiers si besoin, et compte. Elle modifie `count` : c'est une `FnMut`.
    let mut write = |relative: &str, bytes: &[u8]| -> anyhow::Result<()> {
        if !is_safe_relative(relative) {
            bail!("chemin refusé (sortirait du dossier d'extraction) : {relative}");
        }
        let path = out.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("impossible de créer {}", parent.display()))?;
        }
        fs::write(&path, bytes)
            .with_context(|| format!("impossible d'écrire {}", path.display()))?;
        count += 1;
        Ok(())
    };

    write("header.bin", rom.header_bytes())?;
    // Comme ndstool : le programme ARM9, suivi de son bloc final de 12 octets s'il existe.
    let arm9 = [rom.arm9_data(), rom.arm9_footer().unwrap_or_default()].concat();
    write("arm9.bin", &arm9)?;
    write("arm7.bin", rom.arm7_data())?;
    write("y9.bin", rom.arm9_overlay_table())?;
    write("y7.bin", rom.arm7_overlay_table())?;
    if let Some(banner) = rom.banner() {
        write("banner.bin", banner)?;
    }

    // Nommage des overlays ARM7 par ndstool : [INCONNU] (CRA n'en a aucun).
    for overlay in rom.arm9_overlays().iter().chain(rom.arm7_overlays()) {
        let data = rom.overlay_data(overlay).expect("vérifié à l'ouverture");
        write(&format!("overlay/overlay_{:04}.bin", overlay.id), data)?;
    }

    for file in rom.files() {
        write(&format!("data/{}", file.path), file.data)?;
    }

    Ok(count)
}

/// Vrai si `relative` reste dans le dossier d'extraction : morceaux non vides,
/// ni `.` ni `..`, sans `\` ni `:` (qui changeraient de dossier ou de lecteur sous Windows).
///
/// Les noms viennent de la ROM : une ROM piégée pourrait contenir `../../quelque_chose`.
fn is_safe_relative(relative: &str) -> bool {
    relative
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_paths() {
        assert!(is_safe_relative("data/model_hi/body_parts/AB_01_H.nsbmdlz"));
        assert!(is_safe_relative("arm9.bin"));
    }

    #[test]
    fn rejects_escaping_paths() {
        assert!(!is_safe_relative("data/../../Windows/x"));
        assert!(!is_safe_relative("data/./x"));
        assert!(!is_safe_relative("data//x"));
        assert!(!is_safe_relative("C:/x"));
        assert!(!is_safe_relative("data\\..\\x"));
    }
}
