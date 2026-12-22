//! Le commis du banc : il va chercher dans la ROM ce que le menu demande (un aperçu, un
//! combat) sur un **autre fil d'exécution**, pour que la fenêtre ne se fige jamais (Phase 8,
//! sous-étape 7, palier 4).
//!
//! Image : le vendeur (le fil principal, qui dessine la fenêtre) écrit un bon ([`Job`]) et le
//! confie à un commis ; le commis part en réserve (lire et assembler), puis dépose son paquet
//! ([`Done`]) dans une boîte aux lettres. À chaque image, le vendeur y jette un œil sans
//! attendre ([`Loader::poll`]) et installe ce qui est arrivé (l'envoi à la carte graphique
//! reste son travail).
//!
//! En C++, on écrirait `std::thread` + une file protégée par un mutex, et la ROM dans un
//! `std::shared_ptr`. Ici : `std::thread::spawn`, un canal `std::sync::mpsc`, un `Arc<Rom>` ;
//! et le compilateur **vérifie** que tout ce qui passe d'un fil à l'autre le supporte (traits
//! `Send` et `Sync`), au lieu de le découvrir en plantage.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use hadron_rom::Rom;

use super::preview::{Subject, prepare_arena, prepare_robo};
use crate::setup::{Fight, Setup, load_fight};
use hadron_assets::Loadout;

/// Un bon de commande.
pub enum Job {
    /// L'aperçu de notre Robo équipé ainsi.
    Robo(Loadout),
    /// L'aperçu du décor de cette arène.
    Arena(String),
    /// Le combat entier (« Lancer ») ; le réglage dans une `Box`, comme le combat de
    /// [`Done`] : il porte une fiche d'IA entière (`Setup::foe_tuning`).
    Fight(Box<Setup>),
}

/// Un paquet rapporté : l'étiquette de ce qui avait été commandé (pour reconnaître un paquet
/// périmé), et le résultat, réussi ou non.
///
/// Le combat voyage dans une `Box` (un pointeur vers le tas, comme `std::unique_ptr`) : un
/// `enum` a la taille de sa plus grande variante, et sans boîte chaque petit paquet d'aperçu
/// porterait toute la place d'un combat.
pub enum Done {
    Robo(String, anyhow::Result<Subject>),
    Arena(String, anyhow::Result<Subject>),
    Fight(anyhow::Result<Box<Fight>>),
}

/// Le commis : la ROM partagée, et les deux bouts de la boîte aux lettres.
pub struct Loader {
    /// `Arc` (« atomic reference counted ») : plusieurs propriétaires de la même ROM, sur
    /// plusieurs fils ; elle est libérée quand le dernier la lâche. La cloner ne copie que
    /// le pointeur (et ajoute 1 au compteur).
    rom: Arc<Rom>,
    /// L'entrée de la boîte : chaque commis en reçoit une copie (« multiple producers »).
    sender: Sender<Done>,
    /// La sortie, gardée par le vendeur seul (« single consumer »).
    receiver: Receiver<Done>,
}

impl Loader {
    pub fn new(rom: Arc<Rom>) -> Self {
        let (sender, receiver) = channel();
        Self {
            rom,
            sender,
            receiver,
        }
    }

    /// Confie `job` à un nouveau commis, et rend la main aussitôt.
    pub fn send(&self, job: Job) {
        // Ce que le commis emporte : sa copie du pointeur vers la ROM, et de l'entrée de la
        // boîte aux lettres.
        let rom = Arc::clone(&self.rom);
        let sender = self.sender.clone();
        // `move` : la fermeture **prend possession** de `rom`, `sender` et `job` (elle les
        // emporte sur l'autre fil) ; sans `move`, elle n'en aurait qu'un emprunt, refusé ici
        // car le fil peut vivre plus longtemps que cette fonction.
        std::thread::spawn(move || {
            let done = match job {
                Job::Robo(loadout) => Done::Robo(loadout.to_string(), prepare_robo(&rom, &loadout)),
                Job::Arena(name) => {
                    let prepared = prepare_arena(&rom, &name);
                    Done::Arena(name, prepared)
                }
                Job::Fight(setup) => Done::Fight(load_fight(&rom, &setup).map(Box::new)),
            };
            // Si le vendeur est parti (programme fermé), la boîte n'a plus de sortie : l'envoi
            // échoue, et il n'y a rien d'autre à faire que d'abandonner le paquet.
            let _ = sender.send(done);
        });
    }

    /// Un paquet arrivé, s'il y en a un ; sinon `None` tout de suite (on n'attend jamais).
    pub fn poll(&self) -> Option<Done> {
        self.receiver.try_recv().ok()
    }
}
