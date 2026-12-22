//! Le son de la DS, en logiciel (Phase 9, sous-étape 6, [ADR-0013]) : des demandes de sons
//! jusqu'aux échantillons.
//!
//! Image : l'ARM9 est le chef d'orchestre qui dit « joue ce morceau, arrête celui-là » ;
//! le pilote son de l'ARM7 est le musicien qui lit la partition (`SSEQ`) note par note, à
//! environ 192 tics par seconde, et règle les 16 canaux de la puce ; la puce est l'instrument
//! qui mélange ces 16 canaux en un son. Cette crate imite le musicien (le séquenceur,
//! palier 3 d'EXP-057), puis l'instrument (le mélangeur, palier 4).
//!
//! Sans dépendance système, comme `hadron-sim` et `hadron-raster` : aucune carte son, aucun
//! fil d'exécution, calcul en entiers. Tout se vérifie par des tests, contre la mémoire du
//! pilote et les registres relevés dans BizHawk. La sortie vers la carte son vit dans
//! `hadron-client` (palier 5).
//!
//! [ADR-0013]: ../../../docs/decisions/ADR-0013-sequenceur-audio.md

pub mod bank;
pub mod channel;
pub mod chip;
pub mod clock;
pub mod command;
pub mod game;
pub mod nitro;
pub mod resample;
pub mod sequencer;
pub mod tables;

pub use bank::{Bank, Wave};
pub use channel::Channel;
pub use chip::{Chip, Samples, Write};
pub use clock::Arm7;
pub use command::{Arg, Command, Op, read_command};
pub use nitro::{Library, Nitro};
pub use sequencer::{NoteOn, Player, Sequencer, Track};

/// Ce qui peut mal tourner en lisant le son du jeu.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    /// Une commande de partition coupée par la fin des données (adresse de l'octet manquant).
    #[error("partition : il manque l'octet {0:#x}")]
    OutOfData(usize),
    /// Une partie du langage des partitions que CRA n'emploie pas, ou qui attend les canaux
    /// (pas 3e) : le séquenceur s'arrête plutôt que d'inventer.
    #[error("séquenceur : {0} pas encore pris en charge")]
    Unsupported(&'static str),
    /// L'archive son ne se lit pas (banque, ondes).
    #[error("archive son : {0}")]
    Format(String),
}
