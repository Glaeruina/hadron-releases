//! Le seul programme de tests d'intégration de `hadron-raster` (intermède « ménage et
//! optimisation », palier 1). Chaque fichier de `tests/` y devient un module : un programme
//! à compiler et à lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en
//! parallèle.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-raster --test tests bench::`.

// Les aides partagées par plusieurs fichiers.
mod common;

mod bench;
mod probe_frames;
mod raster_scenes;
mod raster_trace;
mod screen2d_trace;
mod screen_trace;
