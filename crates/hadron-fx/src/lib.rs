//! `hadron-fx` : l'arithmétique du jeu, reproduite au bit près.
//!
//! Image : le jeu ne compte pas avec des nombres à virgule, mais avec des **petits traits** :
//! l'unité est coupée en 4096 traits, et 1,5 s'écrit 6144. Cette crate fait exactement les
//! mêmes calculs que lui, avec les mêmes arrondis, pour qu'un combat rejoué donne les mêmes
//! nombres au bit près.
//!
//! Référence : [docs/re/systems/arithmetic.md] (EXP-010). Aucun nombre flottant ici, sauf pour
//! *afficher* une valeur à un humain.
//!
//! [docs/re/systems/arithmetic.md]: ../../../docs/re/systems/arithmetic.md

mod angle;
pub mod billboard;
mod fx32;
pub mod geometry;
pub mod hardware;
pub mod light;
mod matrix33;
pub mod ray;
pub mod texture_matrix;
mod vec3;
pub mod view;

pub use angle::{ATAN, ATAN_SIZE, Angle, SIN_COS, TABLE_SIZE};
pub use fx32::{FRACTION_BITS, Fx32};
pub use matrix33::Matrix33;
pub use vec3::Vec3;
