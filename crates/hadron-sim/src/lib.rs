//! `hadron-sim` : la simulation du combat, sans graphisme ni système (ADR-0001).
//!
//! Image : c'est l'arbitre du match. Il ne dessine rien et n'entend rien ; on lui donne les
//! touches pressées, il fait avancer le combat d'un pas, toujours de la même façon. Deux
//! arbitres qui reçoivent les mêmes touches racontent exactement le même match.
//!
//! Pour l'instant :
//! - le générateur aléatoire du jeu ([`Rand`], EXP-015) ;
//! - les touches et leur lecture ([`Buttons`], [`Pad`], EXP-016) ;
//! - le métronome des pas pour le client ([`cadence`], ADR-0009) ;
//! - les déplacements (`motion`, `vertical`, `direction`, `walk`, `camera`) et leurs réglages
//!   calculés à partir des pièces (`tuning`, EXP-017) ;
//! - le pistolet : la rafale d'un tir (`gun`, EXP-019) ;
//! - la pose d'un Robo : le résultat d'animation de chaque os (`pose`, EXP-019) ;
//! - la saleté des pièces et ses effets (`dirt`, EXP-007, EXP-032) ;
//! - la Fusion pure : la jauge, son activation et l'après-fusion (`soul`, EXP-032) ;
//! - le handicap : les PV de départ réduits d'un Robo (`handicap`, EXP-033).

pub mod adventure;
pub mod ai;
pub mod animation;
pub mod arcade;
pub mod arcade_panel;
pub mod arcade_results;
pub mod arcade_screen;
pub mod arena;
pub mod arena_select;
pub mod bg_effect;
pub mod bomb;
pub mod bout;
pub mod cadence;
pub mod camera;
pub mod cell_anim;
pub mod charge;
pub mod collision;
pub mod combo;
pub mod credits;
pub mod data_clear;
pub mod die;
pub mod direction;
pub mod dirt;
pub mod dummy;
pub mod effects;
pub mod ending;
pub mod fade;
pub mod free_setup;
pub mod garage;
pub mod ground;
pub mod gun;
pub mod handicap;
pub mod hit;
mod input;
pub mod item_view;
pub mod jets;
pub mod kickoff;
pub mod launch;
pub mod launch_effects;
pub mod mission_check;
pub mod motion;
pub mod movie;
pub mod notes;
pub mod options;
pub mod paint;
pub mod part_view;
pub mod parts_viewer;
pub mod pause;
pub mod pod;
pub mod pose;
pub mod push;
mod rand;
pub mod react;
pub mod ready;
pub mod rename;
pub mod rewards;
pub mod rider;
pub mod shop;
pub mod slide;
pub mod soul;
pub mod sound;
pub mod stairs;
pub mod survive;
pub mod title;
pub mod tobe;
pub mod training;
pub mod tuning;
pub mod vertical;
pub mod walk;

pub use input::{Buttons, KeyConfig, Pad};
pub use rand::Rand;
