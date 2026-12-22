//! L'horloge du son (EXP-057, palier 5, pas 5b) : le fil du son de l'ARM7 et la puce, réglés
//! sur le temps de la console, sans relevé.
//!
//! Image : un métronome (le tic du pilote, ≈ 192 par seconde) et un tapis roulant (la puce, qui
//! fabrique un point de son tous les 1 024 cycles). À chaque coup de métronome, le musicien
//! (le séquenceur) pose ses doigts sur les canaux (les écritures des registres), lit le courrier
//! de l'ARM9 (les commandes envoyées) et avance ses partitions. Entre deux coups, le tapis
//! roulant avance seul. Tout se compte en cycles de l'ARM7, en entiers : les mêmes envois aux
//! mêmes instants donnent toujours les mêmes points.
//!
//! Ce qui diffère du vrai : le pilote met quelques centaines de cycles à écrire ses registres
//! (dans le relevé de la puce, 6 304 écritures sur 9 950 tombent avant le mélange qui suit le
//! début du tour, 3 537 après lui, 109 plus tard encore) ; ici, toutes tombent à l'instant du
//! tic.
//!
//! Les tours de réveil : quand l'ARM9 envoie ses commandes et attend que l'ARM7 les ait faites
//! (`SndHeapFlushAndWaitForArm7` : au départ de la musique, au chargement des sons), le fil du
//! son fait un tour sans tic (registres, courrier, partitions sans avancer).

use std::collections::VecDeque;

use crate::chip::MIX_CYCLES;
use crate::nitro::Command;
use crate::tables::DriverTables;
use crate::{AudioError, Chip, Samples, Sequencer, Write};

/// Une image de la DS : 263 lignes de 355 points de 6 cycles `[DS][SOURCE GBATEK]`.
pub const FRAME_CYCLES: u64 = 560_190;

/// Le tic du pilote : 2 728 unités du minuteur 0 (F/64) `[CRA][CONFIRMÉ EXP-057]` (pas 3c :
/// 174 592,03 cycles en moyenne sur 7 934 intervalles).
pub const TIC_CYCLES: u64 = 174_592;

/// Un envoi de l'ARM9 est lu à la première lecture des commandes de l'ARM7 qui le suit de plus
/// de ce délai (son passage par la file d'attente des deux processeurs) `[CRA][hypothèse
/// EXP-057]` : tout seuil de 1 420 à 1 483 range 2 356 des 2 357 envois des relevés de
/// `stage001` et `stage016` au tour où le jeu les lit ; le dernier tombe dans la zone où
/// l'arrivée varie d'un envoi à l'autre (envoi 540 à 1 160 cycles avant le tour).
pub const ARRIVAL: u64 = 1_450;

/// La lecture des commandes vient après l'écriture des registres du tour : 484 cycles après
/// son début, plus 82 par volume, 59 par arrêt et 119 par mise en place d'un canal écrits
/// `[CRA][CONFIRMÉ EXP-057]` (relevés de `stage001` et `stage016` : 15 545 tours sur 15 653 au
/// cycle près ; les autres sont retardés par une interruption, dont +488 quand un envoi de
/// l'ARM9 arrive pendant le tour).
pub fn read_delay(writes: &[Write]) -> u64 {
    484 + writes.iter().map(write_cost).sum::<u64>()
}

/// Le temps que le pilote passe sur une écriture (voir [`read_delay`]).
fn write_cost(write: &Write) -> u64 {
    match write {
        Write::Volume { .. } => 82,
        Write::Stop { .. } => 59,
        Write::Setup { .. } => 119,
        // décision : le coût en cycles de ces deux écritures (minuteur et panoramique seuls),
        // jamais faites dans les relevés, est pris comme celui d'un volume ; les départs sont
        // comptés dans les 484.
        Write::Timer { .. } | Write::Pan { .. } => 82,
        Write::Start { .. } => 0,
    }
}

/// Un envoi qui réveille l'ARM7 est suivi de son tour de réveil ≈ 2 770 cycles plus tard :
/// 2 740 à 2 803 dans les relevés de `stage001` et `stage016` (8 réveils sur 9 ; le 9ᵉ, au
/// chargement, tombe sur un tic) `[CRA][CONFIRMÉ EXP-057]`.
pub const WAKE_DELAY: u64 = 2_770;

/// Le fil du son de l'ARM7 et la puce, sur leur horloge.
#[derive(Debug, Clone)]
pub struct Arm7 {
    /// Le musicien : lecteurs, pistes, canaux du pilote.
    pub sequencer: Sequencer,
    /// La puce son : 16 voix et le mélangeur.
    pub chip: Chip,
    samples: Samples,
    /// Le temps écoulé depuis la création, en cycles de l'ARM7.
    now: u64,
    /// L'instant du prochain mélange, du prochain tic, du prochain tour de réveil.
    next_mix: u64,
    next_tic: u64,
    next_wake: Option<u64>,
    /// Les envois de l'ARM9 pas encore lus : (instant de l'envoi, commandes).
    mail: VecDeque<(u64, Vec<Command>)>,
    /// Les écritures du tour en cours pas encore faites dans la puce : (instant, écriture).
    pending: VecDeque<(u64, Write)>,
    /// Pour les juges : les écritures des registres, notées si on le demande.
    recorded: Option<Vec<Write>>,
    /// Amélioration PC (Phase 13) : le volume de la musique et celui des effets, en pour cent
    /// (100 et 100 : le son du jeu, tel quel), et les lecteurs qui jouent la musique (bit n =
    /// lecteur n), dits par l'ARM9 ([`Arm7::set_volumes`], [`Arm7::set_music_players`]).
    volumes: [u8; 2],
    music_players: u16,
}

impl Arm7 {
    /// Le pilote au repos et la puce muette, au temps 0 ; le premier tic tombe tout de suite,
    /// le premier mélange 1 024 cycles plus tard.
    pub fn new(tables: DriverTables, samples: Samples) -> Self {
        Arm7 {
            sequencer: Sequencer::new(tables),
            chip: Chip::new(),
            samples,
            now: 0,
            next_mix: MIX_CYCLES,
            next_tic: 0,
            next_wake: None,
            mail: VecDeque::new(),
            pending: VecDeque::new(),
            recorded: None,
            volumes: [100; 2],
            music_players: 0,
        }
    }

    /// Le volume de la musique et celui des effets, en pour cent. Chaque voix prend celui du
    /// lecteur qui la joue, gardé pendant sa relâche (le canal n'a plus de piste).
    pub fn set_volumes(&mut self, music: u8, effects: u8) {
        self.volumes = [music, effects];
    }

    /// Les lecteurs qui jouent la musique (bit n = lecteur n).
    pub fn set_music_players(&mut self, players: u16) {
        self.music_players = players;
    }

    /// Le volume de chaque voix d'après son lecteur, avant un mélange.
    fn update_gains(&mut self) {
        if self.volumes == [100; 2] {
            self.chip.gains = [100; 16];
            return;
        }
        for (n, gain) in self.chip.gains.iter_mut().enumerate() {
            if let Some(p) = self.sequencer.channel_player(n) {
                let music = self.music_players & (1 << p) != 0;
                *gain = self.volumes[usize::from(!music)];
            }
        }
    }

    /// Pour les juges : note désormais chaque écriture des registres ([`Arm7::take_recorded`]).
    pub fn record_writes(&mut self) {
        self.recorded = Some(Vec::new());
    }

    /// Les écritures notées depuis le dernier appel, dans l'ordre.
    pub fn take_recorded(&mut self) -> Vec<Write> {
        self.recorded
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Le temps écoulé, en cycles de l'ARM7.
    pub fn now(&self) -> u64 {
        self.now
    }

    /// Le masque des lecteurs qui jouent (zone partagée, `+ 0x04`), tel que l'ARM9 le lit pour
    /// `NNS_SndMain`.
    pub fn playing(&self) -> u16 {
        (0..16)
            .filter(|&p| self.sequencer.player(p).active)
            .fold(0, |mask, p| mask | 1 << p)
    }

    /// L'ARM9 envoie `batch` maintenant (`SND_FlushCommand`) ; avec `wake`, il réveille l'ARM7,
    /// qui fera un tour sans attendre son tic.
    pub fn send(&mut self, batch: Vec<Command>, wake: bool) {
        self.mail.push_back((self.now, batch));
        if wake && self.next_wake.is_none() {
            self.next_wake = Some(self.now + WAKE_DELAY);
        }
    }

    /// Pour les juges, qui reprennent un relevé en cours : l'horloge à `now`, ses prochains
    /// tic, mélange et réveil.
    pub fn set_clock(&mut self, now: u64, next_tic: u64, next_mix: u64, next_wake: Option<u64>) {
        (self.now, self.next_tic, self.next_mix, self.next_wake) =
            (now, next_tic, next_mix, next_wake);
    }

    /// Pour les juges : un envoi fait à l'instant `at`, avant le départ de l'horloge.
    pub fn send_at(&mut self, at: u64, batch: Vec<Command>) {
        self.mail.push_back((at, batch));
    }

    /// Fait avancer le temps de `cycles` ; chaque mélange ajoute son point (gauche, droite) à
    /// `out`, à 33 513 982 / 1 024 ≈ 32 728 points par seconde.
    pub fn run(&mut self, cycles: u64, out: &mut Vec<[i16; 2]>) -> Result<(), AudioError> {
        let end = self.now + cycles;
        // Le prochain événement, tant qu'il tombe avant la fin ; à égalité, une écriture, le
        // tic, le réveil, puis le mélange (qui entend leurs écritures).
        loop {
            let wake = self.next_wake.unwrap_or(u64::MAX);
            let write = self.pending.front().map_or(u64::MAX, |&(at, _)| at);
            let next = write.min(self.next_tic).min(wake).min(self.next_mix);
            if next >= end {
                break;
            }
            if write == next {
                self.now = next;
                let (_, w) = self.pending.pop_front().expect("écriture en tête");
                self.chip.write(&w);
            } else if self.next_tic == next {
                self.now = next;
                self.turn(true)?;
                self.next_tic += TIC_CYCLES;
            } else if wake == next {
                self.now = next;
                self.next_wake = None;
                self.turn(false)?;
            } else {
                self.now = self.next_mix;
                self.update_gains();
                out.push(self.chip.mix(&self.samples));
                self.next_mix += MIX_CYCLES;
            }
        }
        self.now = end;
        Ok(())
    }

    /// Un tour du pilote, réveillé par son alarme (`tic`) ou par l'ARM9 : les registres, le
    /// courrier, les partitions (qui n'avancent qu'au tic).
    fn turn(&mut self, tic: bool) -> Result<(), AudioError> {
        // Les écritures du tour d'avant sont toutes faites : un tour en dure moins de 5 000
        // cycles, deux tours sont séparés d'au moins 2 740.
        for (_, w) in self.pending.drain(..) {
            self.chip.write(&w);
        }
        let writes = self.sequencer.begin_turn(tic);
        let read = self.now + read_delay(&writes);
        // Chaque écriture tombe après le coût de celles d'avant, les départs à la fin, juste
        // avant la lecture `[CRA][règle mesurée ; H-067, L0 hors d'atteinte]` : 83,7 % des points du combat de `stage001`
        // identiques au bit près (le vrai pilote varie de quelques instructions d'un tour à
        // l'autre ; à l'instant du tic, 14,5 %).
        let mut at = self.now;
        for write in &writes {
            let when = match write {
                Write::Start { .. } => read - 1,
                _ => at,
            };
            at += write_cost(write);
            self.pending.push_back((when, *write));
        }
        if let Some(recorded) = self.recorded.as_mut() {
            recorded.extend(writes);
        }
        while let Some((sent, _)) = self.mail.front()
            && sent + ARRIVAL < read
        {
            let (_, batch) = self.mail.pop_front().expect("envoi en tête");
            for command in &batch {
                self.sequencer.apply(command)?;
                if matches!(command, Command::StopChannels) {
                    // `SND_StopTimerArm7` écrit lui-même dans les registres.
                    let cut = (0..16).map(|channel| (read, Write::Stop { channel }));
                    self.pending.extend(cut);
                }
            }
        }
        self.sequencer.turn(tic)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans aucun envoi, le métronome et le tapis roulant tournent à leur cadence : deux images
    /// (1 120 380 cycles) font 1 094 mélanges, tous égaux (le silence), et 7 tics (le 8ᵉ à
    /// 1 222 144).
    #[test]
    fn two_quiet_frames_make_1094_silent_points() {
        // Les valeurs des tables ne servent pas : rien ne joue.
        let tables = DriverTables {
            decibels: [0; 128],
            sine: [0; 33],
            attack: [0; 19],
        };
        let mut arm7 = Arm7::new(tables, Samples::default());
        let mut out = Vec::new();
        arm7.run(2 * FRAME_CYCLES, &mut out).unwrap();
        assert_eq!(out.len(), 1_094);
        assert!(out.iter().all(|&p| p == out[0]));
        assert_eq!(arm7.next_tic, 7 * TIC_CYCLES);
        assert_eq!(arm7.now(), 2 * FRAME_CYCLES);
    }
}
