//! Où les tests trouvent leurs fichiers : la racine du dépôt, la ROM et les relevés
//! (intermède « ménage et optimisation », palier 4). Un seul exemplaire, repris tel quel par
//! les programmes de tests des autres crates (`#[path = "../../hadron-rom/tests/files.rs"]`).
//!
//! Sans ROM ou sans relevé, l'aide le dit et rend `None` : le test s'arrête sans échouer
//! (les consignes du projet : les tests qui ont besoin de la ROM sont ignorés proprement quand elle manque).
//!
//! Chaque programme n'en prend qu'une partie : le reste serait signalé comme inutilisé.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use hadron_rom::Rom;

/// La racine du dépôt : deux dossiers au-dessus de la crate du test (`crates/<crate>/`).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Le chemin de la ROM de référence (USA).
pub fn rom_path() -> PathBuf {
    repo_root().join("rom/cra-usa.nds")
}

/// La ROM, lue et décodée **une seule fois** pour tout le programme de tests, puis prêtée à
/// chaque test ; `None` (et un message) si elle manque.
pub fn rom() -> Option<&'static Rom> {
    shared().map(|rom| &**rom)
}

/// La même ROM, partagée (`Arc`) : pour ce qui la garde, comme le Garage du client.
pub fn shared_rom() -> Option<Arc<Rom>> {
    shared().cloned()
}

fn shared() -> Option<&'static Arc<Rom>> {
    // Le tiroir commun : vide au départ, rempli par le premier test qui le demande ; les
    // tests qui le demandent en même temps attendent ce premier remplissage.
    static ROM: OnceLock<Option<Arc<Rom>>> = OnceLock::new();
    let rom = ROM.get_or_init(|| {
        // Fichier absent : `None`, retenu lui aussi (on ne réessaie pas à chaque test).
        let bytes = std::fs::read(rom_path()).ok()?;
        // Fichier présent mais illisible : c'est une vraie erreur, le test échoue.
        Some(Arc::new(Rom::from_bytes(bytes).expect("ROM lisible")))
    });
    if rom.is_none() {
        eprintln!("ROM absente : test ignoré.");
    }
    rom.as_ref()
}

/// Le relevé `path` (chemin depuis la racine du dépôt, `traces/…`) ; `None` (et un message)
/// s'il manque.
pub fn trace(path: impl AsRef<Path>) -> Option<String> {
    let path = path.as_ref();
    match std::fs::read_to_string(repo_root().join(path)) {
        Ok(text) => Some(text),
        Err(_) => {
            eprintln!("{} absent : test ignoré.", path.display());
            None
        }
    }
}

/// Des octets écrits en hexadécimal, deux chiffres par octet (`"0aff"` → `[0x0A, 0xFF]`).
pub fn hex_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
        .collect()
}

#[test]
fn the_helpers_find_their_files() {
    // La ROM n'est décodée qu'une fois : deux appels prêtent le même exemplaire.
    if let (Some(a), Some(b)) = (rom(), rom()) {
        assert!(std::ptr::eq(a, b));
    }
    assert!(trace("traces/pas-de-tel-releve.log").is_none());
    assert_eq!(hex_bytes("0aff10"), [0x0A, 0xFF, 0x10]);
}
