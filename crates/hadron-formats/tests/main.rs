//! Le seul programme de tests d'intégration de `hadron-formats` (intermède « ménage et
//! optimisation », palier 1). Chaque fichier de `tests/` y devient un module : un programme
//! à compiler et à lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en
//! parallèle.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-formats --test tests rom_2d::`.

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
#[path = "../../hadron-rom/tests/files.rs"]
mod files;
mod rom_2d;
mod rom_animations;
mod rom_body;
mod rom_gun;
mod rom_mat_color;
mod rom_materials;
mod rom_models;
mod rom_nsbmd;
mod rom_parts;
mod rom_scripts;
mod rom_sdat;
mod rom_tex_srt;
mod rom_textures;
mod save;
mod vx;
