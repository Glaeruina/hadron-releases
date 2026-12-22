//! Le launcher de Hadron ([ADR-0017](../../../docs/decisions/ADR-0017-launcher.md)) : il demande au
//! joueur sa copie du jeu, installe Hadron dans un dossier, le met à jour, le lance.
//!
//! Image : la billetterie devant la salle. Elle vérifie le billet (la ROM), remet le programme du
//! jour, et ouvre la porte ; elle ne joue pas elle-même, et n'a aucune image du spectacle.

pub mod app;
mod draw;
pub mod install;
pub mod online;
pub mod package;
pub mod roms;
pub mod texts;

/// Un dossier vide pour un test, à lui seul.
#[cfg(test)]
fn test_dir(name: &str) -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/launcher");
    let dir = root.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dossier de test");
    dir
}
