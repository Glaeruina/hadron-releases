//! Le seul programme de tests d'intégration de `hadron-fx` (intermède « ménage et
//! optimisation », palier 1). Chaque fichier de `tests/` y devient un module : un programme
//! à compiler et à lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en
//! parallèle.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-fx --test tests float_trace::`.

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
#[path = "../../hadron-rom/tests/files.rs"]
mod files;
mod float_trace;
mod geometry_trace;
mod light_trace;
mod matrix_trace;
mod rom_table;
mod trace;
mod view_trace;
