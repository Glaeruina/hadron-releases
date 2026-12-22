//! Le seul programme de tests d'intégration de `hadron-audio` : chaque fichier de `tests/` y
//! devient un module (comme dans les autres crates).
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-audio --test tests sequences::`.

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
mod blip;
mod chip_film;
mod clock_film;
mod content;
mod driver_film;
mod driver_tables;
#[path = "../../hadron-rom/tests/files.rs"]
mod files;
mod game_film;
mod nitro_film;
mod resample;
mod sequences;
