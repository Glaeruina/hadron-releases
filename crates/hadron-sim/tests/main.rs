//! Le seul programme de tests d'intégration de `hadron-sim` (intermède « ménage et
//! optimisation », palier 1). Chaque fichier de `tests/` y devient un module : un programme
//! à compiler et à lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en
//! parallèle.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-sim --test tests camera_trace::`.

mod camera_trace;
mod contact_trace;
mod die_trace;
mod direction_trace;
mod handicap_trace;
mod launch_trace;
mod motion_trace;
mod pad_trace;
mod push_robos;
mod rand_trace;
mod select_trace;
mod soul_trace;
mod vertical_trace;
mod walk_chain;
