//! La couche son de l'ARM9 (NitroSystem) : entre les demandes du jeu (« joue le bruitage 12 de
//! la boîte 0 », « arrête cette poignée en 8 tours ») et les commandes que reçoit le pilote de
//! l'ARM7 (EXP-057, palier 3, pas 3f3 ; règles : `docs/re/systems/sound.md`, « De l'ARM9 au
//! pilote »).
//!
//! Image : le secrétariat du chef d'orchestre. Il tient 16 pupitres (chacun attaché à un
//! lecteur du pilote), une liste de pupitres libres, des groupes (la musique, les bruitages) qui
//! n'ont droit qu'à un nombre de pupitres, et pour chaque pupitre un volume et un fondu. Une
//! fois par tour du jeu (`NNS_SndMain`), il met les volumes à jour, lance ce qui a été préparé
//! et envoie toutes les commandes du tour au pilote.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use hadron_formats::{SoundArchive, read_sequence, read_sequence_archive, read_sound_archive};

use crate::bank::Bank;
use crate::{AudioError, Sequencer};

/// L'archive son du jeu (`music/sound_data.sdat`), et ce qu'on en a déjà lu.
#[derive(Debug, Clone)]
pub struct Library {
    sdat: Arc<[u8]>,
    archive: SoundArchive,
    banks: HashMap<u16, Arc<Bank>>,
    partitions: HashMap<(u16, u16), Arc<[u8]>>,
}

/// Une séquence telle que le jeu la demande : sa partition et sa fiche.
#[derive(Debug, Clone)]
pub struct Request {
    pub data: Arc<[u8]>,
    pub offset: u32,
    pub bank: u16,
    /// Volume de la fiche (0 à 127).
    pub volume: u8,
    pub channel_priority: u8,
    pub player_priority: u8,
    /// Le groupe (« PLAYER » de l'archive) qui la joue.
    pub group: u8,
    /// 1 : une séquence `SSEQ` (`seq_no`) ; 2 : une séquence d'archive (`seq_no`, `index`).
    pub kind: u8,
    pub seq_no: u16,
    pub index: u16,
}

impl Library {
    pub fn new(sdat: Arc<[u8]>) -> Result<Self, AudioError> {
        let archive = read_sound_archive(&sdat).map_err(|e| AudioError::Format(e.to_string()))?;
        Ok(Library {
            sdat,
            archive,
            banks: HashMap::new(),
            partitions: HashMap::new(),
        })
    }

    fn file(&self, n: u16) -> Result<&[u8], AudioError> {
        self.archive
            .file(&self.sdat, n)
            .ok_or(AudioError::Format(format!("fichier {n} absent")))
    }

    /// La séquence n° `seq` (`NNS_SndArcGetSeqInfo`).
    pub fn sequence(&mut self, seq: u16) -> Result<Request, AudioError> {
        let info = self
            .archive
            .sequences
            .get(seq as usize)
            .and_then(Option::as_ref);
        let info = info
            .ok_or(AudioError::Format(format!("séquence {seq} absente")))?
            .info
            .clone();
        let data = match self.partitions.get(&(0, seq)) {
            Some(data) => Arc::clone(data),
            None => {
                let bytes = read_sequence(self.file(info.file)?)
                    .map_err(|e| AudioError::Format(e.to_string()))?;
                let data: Arc<[u8]> = Arc::from(bytes);
                self.partitions.insert((0, seq), Arc::clone(&data));
                data
            }
        };
        Ok(Request {
            data,
            offset: 0,
            bank: info.bank,
            volume: info.volume,
            channel_priority: info.channel_priority,
            player_priority: info.player_priority,
            group: info.player,
            kind: 1,
            seq_no: seq,
            index: 0,
        })
    }

    /// La séquence n° `index` de l'archive de séquences n° `arc` (`NNSi_SndSeqArcGetSeqInfo`).
    pub fn archived(&mut self, arc: u16, index: u16) -> Result<Request, AudioError> {
        let entry = self
            .archive
            .sequence_archives
            .get(arc as usize)
            .and_then(Option::as_ref);
        let file = entry
            .ok_or(AudioError::Format(format!("archive {arc} absente")))?
            .info
            .file;
        // Une poignée à nous sur les octets : la boîte lue ne passe plus par `self`.
        let sdat = Arc::clone(&self.sdat);
        let bytes = self
            .archive
            .file(&sdat, file)
            .ok_or(AudioError::Format(format!("fichier {file} absent")))?;
        let ssar = read_sequence_archive(bytes).map_err(|e| AudioError::Format(e.to_string()))?;
        let s = ssar
            .sequences
            .get(index as usize)
            .ok_or(AudioError::Format(format!(
                "séquence {index} de l'archive {arc} absente"
            )))?
            .clone();
        // La partition commune, gardée une fois par archive (clé 1 + n° : distincte des SSEQ).
        let data = Arc::clone(
            self.partitions
                .entry((1 + arc, u16::MAX))
                .or_insert_with(|| Arc::from(ssar.data)),
        );
        Ok(Request {
            data,
            offset: s.offset,
            bank: s.bank,
            volume: s.volume,
            channel_priority: s.channel_priority,
            player_priority: s.player_priority,
            group: s.player,
            kind: 2,
            seq_no: arc,
            index,
        })
    }

    /// Le rang de la séquence `name` dans l'archive de séquences `arc`
    /// (`SoundSeqArcIndexByName`) : le premier nom égal, sans tenir compte de la casse, les deux
    /// noms coupés à 15 caractères.
    pub fn archived_index_by_name(&self, arc: u16, name: &str) -> Option<u16> {
        let entry = self.archive.sequence_archives.get(arc as usize)?.as_ref()?;
        let position = entry
            .info
            .names
            .iter()
            .position(|n| n.as_deref().is_some_and(|n| same_name(n, name)))?;
        Some(position as u16)
    }

    /// Le numéro de la séquence `name` (`SoundSeqIndexByName`), même règle.
    pub fn sequence_index_by_name(&self, name: &str) -> Option<u16> {
        let position = self.archive.sequences.iter().position(|s| {
            s.as_ref()
                .and_then(|s| s.name.as_deref())
                .is_some_and(|n| same_name(n, name))
        })?;
        Some(position as u16)
    }

    /// La banque n° `bank`, lue une fois.
    pub fn bank(&mut self, bank: u16) -> Result<Arc<Bank>, AudioError> {
        if let Some(b) = self.banks.get(&bank) {
            return Ok(Arc::clone(b));
        }
        let b = Arc::new(Bank::from_sdat(&self.sdat, &self.archive, bank)?);
        self.banks.insert(bank, Arc::clone(&b));
        Ok(b)
    }

    /// Les réglages des groupes (fiches « PLAYER ») : séquences permises, canaux permis, et
    /// s'ils ont un tas à eux (la place pour charger leurs partitions et banques).
    fn group_settings(&self, group: usize) -> Option<(u32, u16, bool)> {
        let info = &self.archive.players.get(group)?.as_ref()?.info;
        Some((
            u32::from(info.max_sequences),
            info.channel_mask,
            info.heap_size != 0,
        ))
    }
}

/// La table des décibels de NitroSystem (`0x020B6434`), lue dans le programme ARM9 de la ROM
/// (`Rom::arm9_data`, chargé en `0x02000000`). Ce n'est **pas** celle du pilote : 20 × log₁₀ du
/// volume (−60 pour 64) là où le pilote prend le carré (−119 pour 64) `[CRA][CONFIRMÉ EXP-057]`.
pub fn arm9_decibels(arm9: &[u8]) -> Result<[i16; 128], AudioError> {
    let at = 0x020B_6434 - 0x0200_0000;
    let bytes = arm9
        .get(at..at + 256)
        .ok_or(AudioError::OutOfData(at + 256))?;
    let mut table = [0i16; 128];
    for (n, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        table[n] = i16::from_le_bytes(*pair);
    }
    Ok(table)
}

/// Deux noms de séquence égaux pour le jeu : en majuscules (caractères ASCII seulement), sur
/// leurs 15 premiers caractères.
fn same_name(a: &str, b: &str) -> bool {
    let cut = |s: &str| {
        s.bytes()
            .take(15)
            .map(|c| c.to_ascii_uppercase())
            .collect::<Vec<u8>>()
    };
    cut(a) == cut(b)
}

/// Une commande pour le pilote de l'ARM7 (`SND_PrepareSeq`, `SND_StartPreparedSeq`,
/// `SND_StopSeq`, `SND_SetPlayerVolume`, `SND_SetPlayerChannelPriority`).
#[derive(Debug, Clone)]
pub enum Command {
    Prepare {
        player: u8,
        data: Arc<[u8]>,
        offset: u32,
        bank: Arc<Bank>,
    },
    Start(u8),
    Stop(u8),
    Volume(u8, i16),
    Priority(u8, u8),
    /// `SND_StopTimer(0xFFFF, …)` (commande 0xD) : les 16 voix de la puce coupées net.
    StopChannels,
}

impl Sequencer {
    /// Exécute une commande de l'ARM9 (`SND_CommandProcArm7`).
    pub fn apply(&mut self, command: &Command) -> Result<(), AudioError> {
        match command {
            Command::Prepare {
                player,
                data,
                offset,
                bank,
            } => self.prepare(
                usize::from(*player),
                Arc::clone(data),
                *offset,
                Arc::clone(bank),
            )?,
            Command::Start(p) => self.start_prepared(usize::from(*p)),
            Command::Stop(p) => self.stop(usize::from(*p)),
            Command::Volume(p, v) => self.set_player_fader(usize::from(*p), *v),
            Command::Priority(p, v) => self.set_player_priority(usize::from(*p), *v),
            Command::StopChannels => self.cut_channels(),
        }
        Ok(())
    }
}

/// Un fondu (`SndFader`) : d'une valeur de départ vers une cible, en un nombre de tours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fader {
    pub origin: i32,
    pub target: i32,
    pub counter: i32,
    pub frames: i32,
}

impl Fader {
    /// La valeur du moment (`NNSi_SndFaderGet`).
    pub fn get(&self) -> i32 {
        if self.counter < self.frames {
            // Division signée, arrondie vers 0, comme `Div32Signed`.
            self.origin + self.counter * (self.target - self.origin) / self.frames
        } else {
            self.target
        }
    }

    /// Vers `target` en `frames` tours, depuis la valeur du moment (`NNSi_SndFaderSet`).
    fn set(&mut self, target: i32, frames: i32) {
        self.origin = self.get();
        self.target = target;
        self.frames = frames;
        self.counter = 0;
    }

    fn finished(&self) -> bool {
        self.counter >= self.frames
    }
}

/// Une poignée du jeu (`SndHandle`), désignée par un numéro choisi par l'appelant.
pub type Handle = u32;

/// Un lecteur de NitroSystem (`SndSeqPlayer`) ; le n° k tient le lecteur k du pilote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NitroPlayer {
    /// 0 libre, 1 en marche, 2 en arrêt par fondu.
    pub state: u8,
    pub started: bool,
    pub start_pending: bool,
    /// Ses commandes de départ sont parties (« étiquette » de commande envoyée).
    pub tag_sent: bool,
    pub kind: u8,
    pub seq_no: u16,
    pub arc_index: u16,
    pub priority: u8,
    pub volume_sent: i16,
    pub initial_volume: u8,
    pub volume: u8,
    pub fader: Fader,
    pub group: Option<u8>,
    pub handle: Option<Handle>,
}

/// Un groupe de lecteurs (`SndPlayerSlot`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    /// Ses lecteurs, par priorité croissante (à égalité, le plus ancien d'abord).
    pub players: Vec<u8>,
    pub max_sequences: u32,
    pub allocatable_channels: u16,
    /// Un tas à lui : un départ y prépare la place ; s'il tient déjà une séquence, il faut la
    /// libérer, et l'ARM9 envoie d'abord les commandes en attente puis attend que l'ARM7 les
    /// ait faites (`SndHeapFlushAndWaitForArm7`).
    pub has_heap: bool,
    /// Le tas tient-il une séquence (au moins un départ depuis le chargement des sons) ?
    pub heap_loaded: bool,
    pub volume: u8,
}

/// La couche NitroSystem entière.
#[derive(Debug, Clone)]
pub struct Nitro {
    pub library: Library,
    /// Volume (0 à 127) → dixièmes de décibel, la table de l'ARM9 ([`arm9_decibels`]).
    decibels: [i16; 128],
    pub players: Vec<NitroPlayer>,
    /// Les lecteurs libres, dans l'ordre où ils seront pris.
    pub free: VecDeque<u8>,
    /// Les lecteurs actifs, par priorité croissante (le premier est le premier sacrifié).
    pub active: Vec<u8>,
    pub groups: Vec<Group>,
    /// Les commandes du tour, envoyées au prochain envoi.
    pending: Vec<Command>,
    /// Les envois faits depuis le dernier [`Nitro::take_sent`], dans l'ordre (un envoi peut
    /// être vide).
    sent: Vec<Vec<Command>>,
    /// Un envoi depuis le dernier [`Nitro::take_woke`] réveille l'ARM7.
    woke: bool,
}

impl Nitro {
    /// NitroSystem après `NNSi_SndPlayerInit` et `NNS_SndArcPlayerSetup` : lecteurs libres
    /// 0 à 15 dans l'ordre, groupes réglés d'après l'archive, au volume 127. `decibels` : la
    /// table de l'ARM9 ([`arm9_decibels`]).
    pub fn new(library: Library, decibels: [i16; 128]) -> Self {
        let groups = (0..32)
            .map(|g| {
                let (max_sequences, allocatable_channels, has_heap) =
                    library.group_settings(g).unwrap_or((0, 0, false));
                Group {
                    players: Vec::new(),
                    max_sequences,
                    allocatable_channels,
                    has_heap,
                    heap_loaded: false,
                    volume: 127,
                }
            })
            .collect();
        Nitro {
            library,
            decibels,
            players: vec![NitroPlayer::default(); 16],
            free: (0..16).collect(),
            active: Vec::new(),
            groups,
            pending: Vec::new(),
            sent: Vec::new(),
            woke: false,
        }
    }

    /// Les envois faits depuis le dernier appel, dans l'ordre.
    pub fn take_sent(&mut self) -> Vec<Vec<Command>> {
        std::mem::take(&mut self.sent)
    }

    /// Un des envois faits depuis le dernier appel devait-il réveiller l'ARM7 ? (Remis à faux.)
    pub fn take_woke(&mut self) -> bool {
        std::mem::take(&mut self.woke)
    }

    /// Une poignée tient-elle un lecteur ?
    pub fn is_bound(&self, handle: Handle) -> bool {
        self.player_of(handle).is_some()
    }

    /// Le lecteur tenu par une poignée.
    fn player_of(&self, handle: Handle) -> Option<u8> {
        self.players
            .iter()
            .position(|p| p.handle == Some(handle))
            .map(|p| p as u8)
    }

    /// Un volume de 0 à 127 en dixièmes de décibel.
    // (Au-delà de 127, le jeu lirait la mémoire qui suit la table. Sans effet : les fiches de
    // l'archive vont de 0 à 127 `[CRA][CONFIRMÉ]`, test
    // `content::every_volume_of_the_archive_fits_the_decibel_table` ; les groupes valent 127 ou
    // 0x68, les fondus vont vers 0 ou 0x7F00.)
    fn db(&self, volume: u8) -> i32 {
        i32::from(self.decibels[usize::from(volume.min(127))])
    }

    /// Range `p` dans `list` après tous ceux de priorité inférieure ou égale.
    fn insert_sorted(players: &[NitroPlayer], list: &mut Vec<u8>, p: u8) {
        let prio = players[usize::from(p)].priority;
        let at = list
            .iter()
            .position(|&q| players[usize::from(q)].priority > prio)
            .unwrap_or(list.len());
        list.insert(at, p);
    }

    /// Démarre une séquence sur la poignée `handle` (`SndArcPlayerStartSeq`,
    /// `SndArcPlayerStartSeqArc`) ; `group` et `priority` : ceux de la fiche si `None`.
    /// Rend vrai si un lecteur a été pris.
    pub fn start(
        &mut self,
        handle: Handle,
        request: &Request,
        group: Option<u8>,
        priority: Option<u8>,
    ) -> Result<bool, AudioError> {
        let group = group.unwrap_or(request.group);
        let priority = priority.unwrap_or(request.player_priority);
        let Some(p) = self.alloc_player(handle, group, priority) else {
            return Ok(false);
        };
        // Le tas du groupe (NNSi_SndPlayerAllocHeap) : s'il tient une séquence, les commandes
        // en attente partent et l'ARM9 attend que l'ARM7, réveillé, les ait faites
        // (`SndHeapFlushAndWaitForArm7`) `[CRA][hypothèse vérifiée EXP-057]` : à vide, rien
        // (`SEQ_BATTLESTART`, premier départ après le chargement), plein, l'envoi et le réveil
        // (`SEQ_BASIC`), dans les relevés de `stage001` et `stage016`.
        let g = &mut self.groups[usize::from(group)];
        if g.has_heap {
            if g.heap_loaded {
                self.flush();
                self.woke = true;
            }
            self.groups[usize::from(group)].heap_loaded = true;
        }
        let bank = self.library.bank(request.bank)?;
        // Préparer (NNSi_SndPlayerPrepareSeq).
        self.pending.push(Command::Prepare {
            player: p,
            data: Arc::clone(&request.data),
            offset: request.offset,
            bank,
        });
        if self.groups[usize::from(group)].allocatable_channels != 0 {
            return Err(AudioError::Unsupported("canaux permis par groupe"));
        }
        let pl = &mut self.players[usize::from(p)];
        pl.started = false;
        pl.start_pending = true;
        pl.tag_sent = false;
        pl.volume_sent = 0;
        pl.initial_volume = request.volume;
        pl.volume = 127;
        pl.fader = Fader::default();
        pl.fader.set(0x7F00, 1);
        pl.state = 1;
        pl.kind = request.kind;
        pl.seq_no = request.seq_no;
        // Seule une séquence d'archive écrit son rang (NNSi_SndPlayerSetSeqArcNo) : une musique
        // laisse celui d'avant (NNSi_SndPlayerSetSeqNo).
        if request.kind == 2 {
            pl.arc_index = request.index;
        }
        self.pending
            .push(Command::Priority(p, request.channel_priority));
        Ok(true)
    }

    /// Un lecteur pour la poignée, dans le groupe (`NNSi_SndPlayerAllocSeqPlayer`).
    fn alloc_player(&mut self, handle: Handle, group: u8, priority: u8) -> Option<u8> {
        self.release(handle);
        let g = usize::from(group);
        if self.groups[g].players.len() as u32 >= self.groups[g].max_sequences {
            let &first = self.groups[g].players.first()?;
            if priority < self.players[usize::from(first)].priority {
                return None;
            }
            self.force_stop(first);
        }
        // Un lecteur libre (NNSi_SndPlayerAllocFreePlayer), sinon le moins prioritaire.
        if self.free.is_empty() {
            let &first = self.active.first()?;
            if priority < self.players[usize::from(first)].priority {
                return None;
            }
            self.force_stop(first);
        }
        let p = self.free.pop_front()?;
        self.players[usize::from(p)].priority = priority;
        Self::insert_sorted(&self.players, &mut self.active, p);
        Self::insert_sorted(&self.players, &mut self.groups[g].players, p);
        let pl = &mut self.players[usize::from(p)];
        pl.group = Some(group);
        pl.handle = Some(handle);
        Some(p)
    }

    /// Les lecteurs du groupe `group` (bit n = lecteur n ; le lecteur n de NitroSystem tient
    /// le lecteur n du pilote).
    pub fn group_players(&self, group: u8) -> u16 {
        (self.players.iter().enumerate())
            .filter(|(_, p)| p.group == Some(group))
            .fold(0, |mask, (n, _)| mask | 1 << n)
    }

    /// Détache une poignée de son lecteur (`NNS_SndHandleReleaseSeq`) : il continue de jouer.
    pub fn release(&mut self, handle: Handle) {
        if let Some(p) = self.player_of(handle) {
            self.players[usize::from(p)].handle = None;
        }
    }

    /// Arrête la séquence d'une poignée, en `frames` tours de fondu (`NNS_SndPlayerStopSeq`).
    pub fn stop_handle(&mut self, handle: Handle, frames: i32) {
        if let Some(p) = self.player_of(handle) {
            self.stop_player(p, frames);
        }
    }

    /// Arrête les lecteurs qui jouent la séquence `index` de l'archive `arc`
    /// (`NNS_SndPlayerStopSeqBySeqArcIdx`).
    pub fn stop_archived(&mut self, arc: u16, index: u16, frames: i32) {
        for p in 0..16u8 {
            let pl = &self.players[usize::from(p)];
            if pl.state != 0 && pl.kind == 2 && pl.seq_no == arc && pl.arc_index == index {
                self.stop_player(p, frames);
            }
        }
    }

    /// Au moins un lecteur joue la séquence `index` de l'archive `arc` (`SoundSeqArcIsPlaying`).
    pub fn is_playing_archived(&self, arc: u16, index: u16) -> bool {
        self.players
            .iter()
            .any(|pl| pl.state != 0 && pl.kind == 2 && pl.seq_no == arc && pl.arc_index == index)
    }

    /// Arrête les lecteurs d'un groupe (`NNS_SndPlayerStopSeqByPlayerNo`).
    pub fn stop_group(&mut self, group: u8, frames: i32) {
        for p in 0..16u8 {
            let pl = &self.players[usize::from(p)];
            if pl.state != 0 && pl.group == Some(group) {
                self.stop_player(p, frames);
            }
        }
    }

    /// Arrête tous les lecteurs (`NNS_SndPlayerStopSeqAll`).
    pub fn stop_all(&mut self, frames: i32) {
        for p in 0..16u8 {
            if self.players[usize::from(p)].state != 0 {
                self.stop_player(p, frames);
            }
        }
    }

    /// Le volume d'un groupe (`NNS_SndPlayerSetPlayerVolume`).
    pub fn set_group_volume(&mut self, group: u8, volume: u8) {
        self.groups[usize::from(group)].volume = volume;
    }

    /// `NNSi_SndPlayerStopSeq` : tout de suite, ou par un fondu vers 0 (priorité 0, état 2).
    fn stop_player(&mut self, p: u8, frames: i32) {
        if self.players[usize::from(p)].state == 0 {
            return;
        }
        if frames == 0 {
            self.force_stop(p);
            return;
        }
        self.players[usize::from(p)].fader.set(0, frames);
        self.set_priority(p, 0);
        self.players[usize::from(p)].state = 2;
    }

    /// Change la priorité d'un lecteur et le reclasse (`NNSi_SndPlayerSetPlayerPriority`).
    fn set_priority(&mut self, p: u8, priority: u8) {
        let group = self.players[usize::from(p)].group;
        if let Some(g) = group {
            self.groups[usize::from(g)].players.retain(|&q| q != p);
        }
        self.active.retain(|&q| q != p);
        self.players[usize::from(p)].priority = priority;
        if let Some(g) = group {
            Self::insert_sorted(&self.players, &mut self.groups[usize::from(g)].players, p);
        }
        Self::insert_sorted(&self.players, &mut self.active, p);
    }

    /// Arrêt immédiat (`NNSi_SndPlayerForceStopSeq`) : coupé s'il était en fondu, puis libéré.
    fn force_stop(&mut self, p: u8) {
        if self.players[usize::from(p)].state == 2 {
            self.pending.push(Command::Volume(p, -723));
        }
        self.pending.push(Command::Stop(p));
        self.shutdown(p);
    }

    /// Libère un lecteur (`NNSi_SndPlayerShutdownPlayer`) : à la fin des libres.
    fn shutdown(&mut self, p: u8) {
        let pl = &mut self.players[usize::from(p)];
        pl.handle = None;
        if let Some(g) = pl.group.take() {
            self.groups[usize::from(g)].players.retain(|&q| q != p);
        }
        self.active.retain(|&q| q != p);
        self.free.push_back(p);
        self.players[usize::from(p)].state = 0;
    }

    /// Arrête tout le son (`NNS_SndStopSoundAll`), les voix de la puce comprises, et envoie
    /// aussitôt les commandes.
    pub fn stop_sound_all(&mut self) {
        self.stop_all(0);
        self.pending.push(Command::StopChannels);
        self.flush();
        // `SND_WaitForCommandProc` : l'ARM9 attend que ce soit fait.
        self.woke = true;
    }

    /// Le tour de NitroSystem (`NNS_SndMain`) : `playing` le masque des lecteurs du pilote qui
    /// jouent (zone partagée). Finit par l'envoi des commandes du tour ([`Nitro::take_sent`]).
    pub fn main(&mut self, playing: u16) {
        // Dans l'ordre de la liste des actifs ; un lecteur libéré en route en sort.
        let order = self.active.clone();
        for p in order {
            if !self.active.contains(&p) {
                continue;
            }
            let i = usize::from(p);
            if !self.players[i].started && self.players[i].tag_sent {
                self.players[i].started = true;
            }
            let pl = &self.players[i];
            if pl.started && playing & (1 << p) == 0 {
                // Sa séquence est finie dans le pilote.
                self.shutdown(p);
                continue;
            }
            // Le fondu avance d'un tour (NNSi_SndFaderUpdate).
            let fader = &mut self.players[i].fader;
            if fader.counter < fader.frames {
                fader.counter += 1;
            }
            let pl = &self.players[i];
            let group = pl.group.map_or(127, |g| self.groups[usize::from(g)].volume);
            let total = self.db(pl.volume)
                + self.db(pl.initial_volume)
                + self.db(group)
                + self.db((pl.fader.get() >> 8) as u8);
            let volume = total.clamp(-0x8000, 0x7FFF) as i16;
            if volume != pl.volume_sent {
                self.pending.push(Command::Volume(p, volume));
                self.players[i].volume_sent = volume;
            }
            if self.players[i].state == 2 && self.players[i].fader.finished() {
                self.force_stop(p);
                continue;
            }
            if self.players[i].start_pending {
                self.pending.push(Command::Start(p));
                self.players[i].start_pending = false;
            }
        }
        self.flush();
    }

    /// L'envoi (`SND_FlushCommand`) : les commandes en attente partent ; les départs qu'elles
    /// contiennent seront « faits » au prochain tour.
    fn flush(&mut self) {
        for p in &mut self.players {
            if p.state != 0 {
                p.tag_sent = true;
            }
        }
        let batch = std::mem::take(&mut self.pending);
        self.sent.push(batch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fader_goes_linearly_and_truncates_toward_zero() {
        // Départ d'un lecteur : de 0 vers 0x7F00 en 1 tour.
        let mut f = Fader::default();
        f.set(0x7F00, 1);
        assert_eq!((f.get(), f.finished()), (0, false));
        f.counter += 1;
        assert_eq!((f.get(), f.finished()), (0x7F00, true));
        // Arrêt en 3 tours : 0x7F00 + k × (0 − 0x7F00) / 3, la division arrondie vers 0.
        f.set(0, 3);
        let mut seen = vec![f.get()];
        for _ in 0..3 {
            f.counter += 1;
            seen.push(f.get());
        }
        // 32 512 − 10 837 (−10 837,3 arrondi vers 0) puis 32 512 − 21 674 : un arrondi vers le
        // bas donnerait 21 674 et 10 837.
        assert_eq!(seen, vec![32512, 21675, 10838, 0]);
    }

    #[test]
    fn a_fader_restarts_from_where_it_is() {
        let mut f = Fader {
            origin: 0,
            target: 100,
            counter: 1,
            frames: 4,
        };
        // À 25 : un nouveau fondu part de 25.
        f.set(-100, 2);
        assert_eq!((f.origin, f.target, f.counter, f.frames), (25, -100, 0, 2));
    }
}
