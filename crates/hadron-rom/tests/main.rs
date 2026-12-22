//! Le seul programme de tests d'intégration de `hadron-rom` (intermède « ménage et
//! optimisation », palier 1). Chaque fichier de `tests/` y devient un module : un programme
//! à compiler et à lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en
//! parallèle.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-rom --test tests rom_fat::`.

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
mod files;
mod rom_fat;
mod rom_fnt;
mod rom_header;
mod rom_lz10;
mod rom_narc;
mod rom_overlays;
