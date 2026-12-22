//! La couche son du jeu côté ARM9 : entre les demandes du combat (le carnet des sons de
//! `hadron-sim` : « joue la case 21 du pupitre du Robo 1 », « la musique de l'arène ») et
//! NitroSystem (EXP-057, palier 3, pas 3f3 ; règles : `docs/re/systems/sound.md`, « La couche du
//! jeu »).
//!
//! Image : le jeu a des pupitres de bruitages (31 cases par Robo, 8 pour l'arène, une table
//! commune pour les écrans) ; chaque case est une poignée liée par son nom à un bruitage de
//! l'archive. Jouer une case la fait partir au plus une fois par image ; la musique a sa propre
//! poignée, et une pile pour revenir à celle d'avant.

use crate::AudioError;
use crate::nitro::{Handle, Nitro};

/// Une poignée de son étendue (`SoundHandleEx`, 0x18 octets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundHandleEx {
    /// La poignée de NitroSystem qu'elle contient.
    pub handle: Handle,
    /// L'image (compteur des VBlank) de son dernier départ.
    pub last_start: u32,
    /// −1 : ceux de la fiche de la séquence.
    pub group: i32,
    pub priority: i32,
    pub arc: i32,
    /// −1 : case vide, ne joue jamais.
    pub index: i32,
}

impl SoundHandleEx {
    /// Une poignée vide (`SoundHandleExInit`).
    pub fn new(handle: Handle) -> Self {
        SoundHandleEx {
            handle,
            last_start: 0,
            group: -1,
            priority: -1,
            arc: -1,
            index: -1,
        }
    }
}

/// Un appel à NitroSystem (ce que les juges comparent aux lignes `nA` des relevés).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NitroCall {
    /// `NNS_SndArcPlayerStartSeqArcEx` (poignée, groupe, priorité, archive, rang ; banque −1).
    StartArchived {
        handle: Handle,
        group: i32,
        priority: i32,
        arc: i32,
        index: i32,
    },
    /// `NNS_SndArcPlayerStartSeqEx` (poignée, groupe, séquence ; banque et priorité −1).
    StartSequence {
        handle: Handle,
        group: i32,
        seq: i32,
    },
    /// `NNS_SndPlayerStopSeq` (poignée, tours de fondu).
    Stop { handle: Handle, frames: i32 },
    /// `NNS_SndPlayerStopSeqBySeqArcIdx` (archive, rang, tours de fondu).
    StopArchived { arc: i32, index: i32, frames: i32 },
    /// `NNS_SndHandleReleaseSeq`.
    Release(Handle),
    /// `NNS_SndStopSoundAll`.
    StopSoundAll,
}

/// Les poignées fixes du jeu.
pub mod handles {
    use crate::nitro::Handle;
    /// La case `case` du pupitre du Robo `robo` (0 ou 1).
    pub fn robo(robo: usize, case: usize) -> Handle {
        0x100 * (1 + robo as Handle) + case as Handle
    }
    pub fn stage(case: usize) -> Handle {
        0x1000 + case as Handle
    }
    pub fn common(n: usize) -> Handle {
        0x2000 + n as Handle
    }
    /// La musique (`SoundBgmHandle`) et les sons rythmés (`SoundCueHandle`).
    pub const BGM: Handle = 0x3000;
    pub const CUE: Handle = 0x3001;
}

/// Les séquences que `SoundBgmPlay` ne retient pas comme « musique en cours » : les jingles
/// `SEQ_BATTLESTART`, `DRAW`, `WIN`, `LOSE`, `PERFECT` (0xB à 0xF) et 0x34.
fn kept_as_bgm(seq: i32) -> bool {
    !(0xB..=0xF).contains(&seq) && seq != 0x34
}

/// La couche son du jeu, avec la couche NitroSystem qu'elle appelle.
#[derive(Debug, Clone)]
pub struct GameSound {
    pub nitro: Nitro,
    /// Les pupitres des Robos (31 cases chacun).
    pub robos: Vec<Vec<SoundHandleEx>>,
    /// La table de l'arène (8 cases).
    pub stage: Vec<SoundHandleEx>,
    /// La table commune des écrans (71 cases).
    pub common: Vec<SoundHandleEx>,
    /// La poignée des sons rythmés (`SoundCueHandle`), seule dans sa table.
    pub cue: Vec<SoundHandleEx>,
    /// La musique en cours (`SoundBgmCurrent`), −1 : aucune (ou un jingle).
    pub bgm_current: i32,
    /// La pile de la musique (`SoundBgmStack`, 10 places) : le jeu de sons et la musique.
    pub bgm_stack: Vec<(i32, i32)>,
    /// Le jeu de sons chargé (`SoundSetCurrent` : 2 les écrans, 3 le combat, 4 les films ; −1
    /// aucun).
    pub set_current: i32,
    calls: Vec<NitroCall>,
    /// La musique dépilée juste après un KO ([`GameSound::bgm_play_late`]) : sa séquence et
    /// les images qui restent avant qu'elle parte vraiment.
    late: Option<(i32, i32)>,
}

/// Les images entre la musique dépilée juste après un KO et sa première note, dans le jeu
/// (la lecture de ses données sur la cartouche ; seulement ce moment-là, choix du
/// développeur) : `SEQ_PREBATTLE` (42) `[CRA][hypothèse vérifiée EXP-073 : 14 images aux cinq
/// départs relevés du jour 1, aucune voix avant l'arrêt]`, les autres 12 `[INCONNU]` (jamais
/// mesurées : après un KO, les relevés ne dépilent que la 42 ; la scène de fin arrête la musique
/// 12 images après l'avoir dépilée, si bien qu'un délai d'au moins 12 ne s'entend jamais).
fn late_start_delay(seq: i32) -> i32 {
    match seq {
        42 => 14,
        _ => 12,
    }
}

/// Où se trouve une poignée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Table {
    Robo(usize),
    Stage,
    Common,
    Cue,
}

impl GameSound {
    /// Le son du jeu, sans pupitre ni musique, au-dessus de `nitro`.
    pub fn new(nitro: Nitro) -> Self {
        GameSound {
            nitro,
            robos: Vec::new(),
            stage: (0..8)
                .map(|n| SoundHandleEx::new(handles::stage(n)))
                .collect(),
            common: (0..71)
                .map(|n| SoundHandleEx::new(handles::common(n)))
                .collect(),
            cue: vec![SoundHandleEx::new(handles::CUE)],
            bgm_current: -1,
            bgm_stack: Vec::new(),
            set_current: -1,
            calls: Vec::new(),
            late: None,
        }
    }

    /// Les appels faits à NitroSystem depuis le dernier appel (pour les juges).
    pub fn take_calls(&mut self) -> Vec<NitroCall> {
        std::mem::take(&mut self.calls)
    }

    fn table(&mut self, table: Table) -> &mut Vec<SoundHandleEx> {
        match table {
            Table::Robo(r) => &mut self.robos[r],
            Table::Stage => &mut self.stage,
            Table::Common => &mut self.common,
            Table::Cue => &mut self.cue,
        }
    }

    /// Ajoute un pupitre de Robo, ses 31 cases vides ; rend son numéro.
    pub fn add_robo(&mut self) -> usize {
        let r = self.robos.len();
        self.robos.push(
            (0..31)
                .map(|n| SoundHandleEx::new(handles::robo(r, n)))
                .collect(),
        );
        r
    }

    /// Ajoute le pupitre d'un Robo et relie ses 31 cases par leur nom, comme
    /// `RoboSeTableCreate` (archive 0 `SEQ_BATTLE`, groupe de la fiche) : les noms fixes, ceux
    /// des fiches (`body` : `Body::sounds`, `gun` : `Gun::sounds`, `bomb` : bombe `+ 0x50` et
    /// `+ 0x70`, `pod` : pod `+ 0x60` et `+ 0x80`) ; les cases 11, 16 et 25 restent vides.
    /// Rend son numéro.
    pub fn add_robo_named(
        &mut self,
        body: [&str; 5],
        gun: [&str; 2],
        bomb: [&str; 2],
        pod: [&str; 2],
    ) -> usize {
        let r = self.add_robo();
        let fixed = |case: usize| match case {
            0 => Some("SE_CANO_ROT_L"),
            1 => Some("SE_CANO_ROT_H"),
            2 => Some("SE_CANO_BOU"),
            3 => Some("SE_CANO_TRA"),
            4 => Some("SE_BODYPULL_S"),
            5 => Some("SE_BODYPULL_L"),
            6 => Some("SE_LAND_L"),
            7 => Some("SE_LAND_S"),
            12 => Some("SE_HIT_ROBO_MAG"),
            17 => Some("SE_SOULBOOST1"),
            20 => Some("SE_HIT_GUN_WAL"),
            21 => Some("SE_HIT_GUN_ROBO"),
            22 => Some("SE_HIT_GUN_MUTEKI"),
            23 => Some("SE_OVERLOAD"),
            27 => Some("SE_BOMBCUR"),
            29 => Some("SE_HIT_POD_WAL"),
            _ => None,
        };
        for case in 0..31 {
            let name = fixed(case).or(match case {
                8 => Some(body[0]),
                9 => Some(body[1]),
                10 | 15 => Some(body[2]),
                13 => Some(body[3]),
                14 => Some(body[4]),
                18 => Some(gun[0]),
                19 => Some(gun[1]),
                24 => Some(bomb[0]),
                26 => Some(bomb[1]),
                28 => Some(pod[0]),
                30 => Some(pod[1]),
                _ => None,
            });
            let priority = match case {
                10 | 15 => 0x7D,
                13 | 14 | 23 => 0x7E,
                17 => 0x7F,
                _ => -1,
            };
            if let Some(name) = name {
                self.bind_by_name(Table::Robo(r), case, -1, priority, 0, name);
            }
        }
        r
    }

    /// Relie les 8 cases de la table de l'arène par leur nom, comme `StageSeTableCreate`
    /// (priorité 0x7F) : 6 noms fixes, puis ceux de la fiche de l'arène (`+ 0x80`, `+ 0x90`).
    pub fn bind_stage_named(&mut self, sheet: [&str; 2]) {
        let names = [
            "SE_POSE",
            "SE_CURMOV",
            "SE_DECIDE",
            "SE_CANCEL",
            "SE_ALERT_TIME",
            "SE_CANO_FIRE",
            sheet[0],
            sheet[1],
        ];
        for (case, name) in names.iter().enumerate() {
            self.bind_by_name(Table::Stage, case, -1, 0x7F, 0, name);
        }
    }

    /// Relie une case à une séquence d'archive (`SoundHandleExBind`, banque déjà chargée).
    pub fn bind(
        &mut self,
        table: Table,
        case: usize,
        group: i32,
        priority: i32,
        arc: i32,
        index: i32,
    ) {
        let h = &mut self.table(table)[case];
        h.group = group;
        h.priority = priority;
        h.arc = arc;
        h.index = index;
    }

    /// Relie une case à une séquence d'archive par son nom (`SoundHandleExBindByName`) : rang −1
    /// si le nom n'y est pas.
    pub fn bind_by_name(
        &mut self,
        table: Table,
        case: usize,
        group: i32,
        priority: i32,
        arc: u16,
        name: &str,
    ) {
        let index = self
            .nitro
            .library
            .archived_index_by_name(arc, name)
            .map_or(-1, i32::from);
        self.bind(table, case, group, priority, i32::from(arc), index);
    }

    /// Joue une case (`SoundHandleExPlay`) à l'image `vblank` (compteur des VBlank) ; `group` :
    /// celui de la case si `None`.
    fn play(
        &mut self,
        table: Table,
        case: usize,
        group: Option<i32>,
        vblank: u32,
    ) -> Result<(), AudioError> {
        let h = self.table(table)[case];
        let group = group.unwrap_or(h.group);
        if h.index == -1 {
            return Ok(());
        }
        // Quatre sons de menu (archive 2, rangs 0x17 à 0x1A) attendent 20 images.
        if h.arc == 2 && (0x17..=0x1A).contains(&h.index) && vblank <= h.last_start.wrapping_add(20)
        {
            return Ok(());
        }
        // Une fois par image au plus ; un refus ne change rien.
        if h.last_start == vblank {
            return Ok(());
        }
        self.table(table)[case].last_start = vblank;
        self.calls.push(NitroCall::StartArchived {
            handle: h.handle,
            group,
            priority: h.priority,
            arc: h.arc,
            index: h.index,
        });
        let request = self.nitro.library.archived(h.arc as u16, h.index as u16)?;
        let opt = |v: i32| (v >= 0).then_some(v as u8);
        self.nitro
            .start(h.handle, &request, opt(group), opt(h.priority))?;
        Ok(())
    }

    /// Arrête la poignée d'une case, en `fade` images ÷ `frames_per_tour` (`SoundSeqStopFade`).
    fn stop_fade(&mut self, table: Table, case: usize, fade: i32, frames_per_tour: i32) {
        let h = self.table(table)[case].handle;
        if self.nitro.is_bound(h) {
            let frames = fade.clamp(0, 0xFFFF) / frames_per_tour;
            self.calls.push(NitroCall::Stop { handle: h, frames });
            self.nitro.stop_handle(h, frames);
        }
    }

    /// `RoboSePlay`.
    pub fn robo_play(&mut self, robo: usize, case: usize, vblank: u32) -> Result<(), AudioError> {
        self.play(Table::Robo(robo), case, None, vblank)
    }

    /// `RoboSeStop`.
    pub fn robo_stop(&mut self, robo: usize, case: usize, fade: i32, frames_per_tour: i32) {
        self.stop_fade(Table::Robo(robo), case, fade, frames_per_tour);
    }

    /// `RoboSeStopArc` : arrête tous les lecteurs qui jouent la séquence de la case (fondu non
    /// divisé, `SoundHandleExStopBySeqArc`).
    pub fn robo_stop_archived(&mut self, robo: usize, case: usize, fade: i32) {
        let h = self.robos[robo][case];
        let frames = fade.clamp(0, 0xFFFF);
        self.calls.push(NitroCall::StopArchived {
            arc: h.arc,
            index: h.index,
            frames,
        });
        self.nitro
            .stop_archived(h.arc as u16, h.index as u16, frames);
    }

    /// `StageSePlay`.
    pub fn stage_play(&mut self, case: usize, vblank: u32) -> Result<(), AudioError> {
        self.play(Table::Stage, case, None, vblank)
    }

    /// `StageSeStop`.
    pub fn stage_stop(&mut self, case: usize, fade: i32, frames_per_tour: i32) {
        self.stop_fade(Table::Stage, case, fade, frames_per_tour);
    }

    /// `SoundCommonSePlay`.
    pub fn common_play(&mut self, n: usize, vblank: u32) -> Result<(), AudioError> {
        self.play(Table::Common, n, None, vblank)
    }

    /// `CommonSeStop`.
    pub fn common_stop(&mut self, n: usize, fade: i32, frames_per_tour: i32) {
        self.stop_fade(Table::Common, n, fade, frames_per_tour);
    }

    /// `SoundCuePlay` : la poignée des sons rythmés, détachée puis reliée (sans charger de
    /// banque), jouée sur le groupe 10 (mode 1) ou 11.
    pub fn cue_play(
        &mut self,
        mode: i32,
        arc: i32,
        index: i32,
        vblank: u32,
    ) -> Result<(), AudioError> {
        self.release_cue();
        self.bind(Table::Cue, 0, -1, -1, arc, index);
        self.play(Table::Cue, 0, Some(if mode == 1 { 10 } else { 11 }), vblank)
    }

    /// `SoundHandleExRelease` de la poignée des sons rythmés : détachée (le son continue),
    /// remise à vide.
    fn release_cue(&mut self) {
        self.calls.push(NitroCall::Release(handles::CUE));
        self.nitro.release(handles::CUE);
        self.cue[0] = SoundHandleEx::new(handles::CUE);
    }

    /// `SoundBgmStop` : fondu de `frames` tours (non divisé), puis la poignée est détachée ;
    /// une musique dépilée après un KO qui n'est pas encore partie ne partira pas.
    pub fn bgm_stop(&mut self, frames: i32) {
        self.late = None;
        if self.nitro.is_bound(handles::BGM) {
            self.calls.push(NitroCall::Stop {
                handle: handles::BGM,
                frames,
            });
            self.nitro.stop_handle(handles::BGM, frames);
            self.calls.push(NitroCall::Release(handles::BGM));
            self.nitro.release(handles::BGM);
        }
        self.bgm_current = -1;
    }

    /// `SoundBgmPlay` : rien si c'est déjà la musique en cours ; sinon l'ancienne est arrêtée
    /// net et la nouvelle part sur le groupe 0.
    pub fn bgm_play(&mut self, seq: i32) -> Result<(), AudioError> {
        if seq == self.bgm_current {
            return Ok(());
        }
        self.bgm_stop(0);
        if seq < 0 {
            return Ok(());
        }
        self.calls.push(NitroCall::StartSequence {
            handle: handles::BGM,
            group: 0,
            seq,
        });
        let request = self.nitro.library.sequence(seq as u16)?;
        if self.nitro.start(handles::BGM, &request, Some(0), None)? && kept_as_bgm(seq) {
            self.bgm_current = seq;
        }
        Ok(())
    }

    /// `SoundBgmPlay` de la musique dépilée juste après un KO : l'appel est fait (et noté) tout
    /// de suite, mais la séquence ne part qu'après son délai ([`late_start_delay`], compté par
    /// [`GameSound::late_tick`]) ; arrêtée avant, elle ne s'entend jamais.
    pub fn bgm_play_late(&mut self, seq: i32) {
        if seq == self.bgm_current {
            return;
        }
        self.bgm_stop(0);
        if seq < 0 {
            return;
        }
        self.calls.push(NitroCall::StartSequence {
            handle: handles::BGM,
            group: 0,
            seq,
        });
        if kept_as_bgm(seq) {
            self.bgm_current = seq;
        }
        // Partie, une séquence s'entend à l'image suivante : elle part une image plus tôt.
        self.late = Some((seq, late_start_delay(seq) - 1));
    }

    /// `frames` images de plus pour la musique dépilée après un KO : son délai fini, elle part.
    pub fn late_tick(&mut self, frames: i32) -> Result<(), AudioError> {
        let Some((seq, left)) = self.late.as_mut() else {
            return Ok(());
        };
        *left -= frames;
        if *left > 0 {
            return Ok(());
        }
        let seq = *seq;
        self.late = None;
        let request = self.nitro.library.sequence(seq as u16)?;
        self.nitro.start(handles::BGM, &request, Some(0), None)?;
        Ok(())
    }

    /// `PlaySoundA` : « STOP » arrête la musique ; un nom inconnu ne fait rien.
    pub fn play_sound_a(&mut self, name: &str) -> Result<(), AudioError> {
        if name == "STOP" {
            self.bgm_stop(0);
            return Ok(());
        }
        match self.nitro.library.sequence_index_by_name(name) {
            Some(seq) => self.bgm_play(i32::from(seq)),
            None => Ok(()),
        }
    }

    /// `SoundBgmStatePush` : retient le jeu de sons et la musique en cours (10 places au plus).
    pub fn bgm_push(&mut self) {
        if self.bgm_stack.len() < 10 {
            self.bgm_stack.push((self.set_current, self.bgm_current));
        }
    }

    /// `SoundBgmStatePop`, la moitié de la pile : le jeu de sons et la musique retenus ; c'est
    /// l'appelant qui recharge le jeu s'il diffère (`SoundSetLoad`), puis rejoue la musique.
    // décision : une pile vide rend le jeu en cours et aucune musique ; le jeu lirait sa case 0
    // (−1, −1 une fois vidée) et rechargerait le jeu « −1 ». Seuls nos combats d'essai, hors de
    // `--game`, partent sans pile.
    pub fn bgm_pop(&mut self) -> (i32, i32) {
        self.bgm_stack.pop().unwrap_or((self.set_current, -1))
    }

    /// `SoundBgmPlayersStopFade` : les bruitages (groupes 10 et 11) arrêtés, fondu de `fade`
    /// images ÷ `frames_per_tour`.
    pub fn effects_stop_fade(&mut self, fade: i32, frames_per_tour: i32) {
        let frames = fade / frames_per_tour;
        for group in [10, 11] {
            self.nitro.stop_group(group, frames);
        }
    }

    /// `SoundStopAll` : tout s'arrête, la musique et les sons rythmés sont détachés.
    pub fn stop_all(&mut self) {
        self.bgm_current = -1;
        self.calls.push(NitroCall::StopSoundAll);
        self.nitro.stop_sound_all();
        self.calls.push(NitroCall::Release(handles::BGM));
        self.nitro.release(handles::BGM);
        self.release_cue();
    }
}
