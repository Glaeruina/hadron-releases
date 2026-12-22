//! `hadron-difftest` : rejouer les relevés du jeu original dans notre simulation, pour les
//! comparer pas à pas.
//!
//! Image : deux élèves recopient la même dictée. On ne relit pas tout : on cherche le
//! **premier mot** où les copies diffèrent ; c'est là que l'erreur commence.
//!
//! En vrai : BizHawk joue une scène et écrit un **relevé** (`tools/bizhawk-lua/`) ; un
//! [`Film`] en tire les touches lues et l'état de départ, notre simulation le rejoue, et les
//! tests comparent chaque pas à celui du jeu. Le premier comparateur (`diff`, sur le squelette
//! `Combat` de la Phase 4, avec la commande `hadron difftest`) a été retiré au palier 4 de
//! l'intermède « ménage et optimisation » : les films faisaient tout son travail.

mod brush;
mod film;
mod start;

pub use brush::{BrushTour, read_brush_log};
pub use film::{Film, FilmError, FilmStep, FoeStart, our_camera};
pub use start::Start;
