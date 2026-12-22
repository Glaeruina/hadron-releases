//! Le son d'un combat, branché sur la ROM (EXP-057, palier 5, partie 5a).
//!
//! Image : la simulation tient un carnet (« le Robo 1 a appuyé sur la case 18 de son pupitre »),
//! `hadron-audio` sait faire sonner une case déjà branchée. Ce module fait le lien : il branche
//! les pupitres d'après les fiches des pièces (le nom du son du pistolet est écrit dans la fiche
//! du pistolet…), puis lit le carnet de chaque tour et appuie sur les bonnes cases.
//!
//! Il vit ici, pas dans `hadron-audio` : `hadron-audio` ne connaît ni la simulation ni les
//! fiches (ADR-0013) ; `hadron-assets` connaît les deux.
//!
//! Pas 5b : chaque tour du jeu (2 images) fait aussi tourner l'horloge du son
//! ([`hadron_audio::Arm7`]) et rend ses points, ≈ 32 728 par seconde.

use std::sync::Arc;

use hadron_audio::clock::FRAME_CYCLES;
use hadron_audio::game::{GameSound, Table};
use hadron_audio::nitro::{Library, Nitro, arm9_decibels};
use hadron_audio::tables::DriverTables;
use hadron_audio::{Arm7, Samples};
use hadron_formats::{
    BODY_SIZE, BOMB_SIZE, Body, Bomb, GUN_SIZE, Gun, POD_SIZE, Pod, STAGE_SIZE, Stage, StageSlot,
    read_sound_archive, text,
};
use hadron_rom::Rom;
use hadron_sim::sound::{EndMusic, Music, SoundRequest};

use crate::tuning::read_sheet;
use crate::{AssetError, Loadout, plain_file};

/// En combat, un tour du jeu dure 2 images (`FramesSinceLastTick`) : le compteur d'images
/// avance d'autant à chaque tour, et les fondus des arrêts par case sont divisés par 2.
const FRAMES_PER_TOUR: u32 = 2;

/// L'envoi de `NNS_SndMain` à l'ARM7 tombe 425 000 à 440 000 cycles après le début de
/// l'image (1 180 envois sur 1 186, EXP-057 pas 3f2) ; on prend le milieu.
const SEND_AT: u64 = 432_000;

/// Le chemin de l'archive son dans la ROM.
const SDAT: &str = "music/sound_data.sdat";

/// La table commune des écrans (`SoundCommonSeTableBind`, `0x02036148`), case par case :
/// (groupe, priorité, archive de séquences, nom) ; −1 : la valeur de la fiche de la séquence
/// `[CRA][code lu ; noms relus dans l'ARM9]`.
const COMMON_TABLE: [(i32, i32, u16, &str); 71] = [
    (-1, -1, 0, "SE_ALERT_TIME"),
    (-1, -1, 0, "SE_ATTK_HIGE"),
    (-1, -1, 0, "SE_ATTK_M_L"),
    (-1, -1, 0, "SE_EXPLO_H"),
    (-1, -1, 0, "SE_DECIDE"),
    (-1, -1, 0, "SE_CANCEL"),
    (-1, -1, 0, "SE_CURMOV"),
    (-1, -1, 2, "SE_DECIDEB"),
    (-1, -1, 2, "SE_CANCELB"),
    (-1, -1, 2, "SE_CURMOVB"),
    (-1, -1, 2, "SE_SHOPWINDOW"),
    (-1, -1, 2, "SE_MENUOPEN"),
    (-1, -1, 2, "SE_MENUCLOSE"),
    (-1, -1, 2, "SE_MENUROTATE"),
    (-1, -1, 2, "SE_AREYOUOK"),
    (-1, -1, 2, "SE_INPUT"),
    (-1, -1, 2, "SE_DELETE"),
    (-1, -1, 2, "SE_BUY"),
    (-1, -1, 2, "SE_SELL"),
    (-1, -1, 2, "SE_DIOOPEN"),
    (-1, -1, 2, "SE_COUNT"),
    (-1, 0x7F, 2, "SE_CLASSUP"),
    (-1, 0x7F, 2, "SE_LEVELUP"),
    (-1, -1, 2, "SE_ARMSCHANGE"),
    (-1, -1, 2, "SE_BODYTOUCH"),
    (-1, -1, 2, "SE_BODYMOVE"),
    (11, -1, 2, "SE_SKYERTRANS"),
    (-1, -1, 2, "SE_CAMERAMOVE"),
    (-1, -1, 2, "SE_CAMERAZOOM"),
    (-1, -1, 2, "SE_TURNTABLE"),
    (-1, -1, 2, "SE_POLISH1"),
    (-1, -1, 2, "SE_POLISH2"),
    (-1, -1, 2, "SE_POLISH3"),
    (-1, -1, 2, "SE_POLISH4"),
    (11, -1, 2, "SE_POLISHCOMP"),
    (11, -1, 2, "SE_COMMUFIND"),
    (11, -1, 2, "SE_COMMUEXC"),
    (11, -1, 2, "SE_COMMURECEIVE"),
    (11, -1, 2, "SE_GETTROPHY"),
    (11, -1, 2, "SE_SAVEOK"),
    (11, -1, 2, "SE_SAVEFAIL"),
    (10, -1, 1, "SE_CLOSET"),
    (10, -1, 1, "SE_DOOR"),
    (10, -1, 1, "SE_SCHOOLDOOR"),
    (11, -1, 1, "SE_CHIME"),
    (10, -1, 1, "SE_SHOHJI"),
    (10, -1, 1, "SE_MANDOWN"),
    (10, -1, 1, "SE_KNOCK"),
    (10, -1, 1, "SE_RUNAWAY"),
    (11, -1, 1, "SE_DIVE"),
    (11, -1, 1, "SE_SIREN"),
    (10, -1, 1, "SE_PARROTCRY"),
    (10, -1, 1, "SE_FOOT"),
    (10, -1, 1, "SE_AIR_DOOR"),
    (11, -1, 1, "SE_HAKUSHU"),
    (11, -1, 1, "SE_PHONECALL"),
    (-1, -1, 1, "SE_HELI"),
    (-1, -1, 2, "SE_GETTROPHY"),
    (-1, -1, 2, "SE_TURNTABLE"),
    (11, -1, 1, "SE_SAKIENERGY"),
    (11, -1, 1, "SE_SEAWAVE2"),
    (10, -1, 2, "SE_BUY"),
    (10, -1, 2, "SE_SELL"),
    (10, -1, 2, "SE_GETTROPHY"),
    (10, -1, 0, "SE_GUN_BUBB"),
    (10, -1, 2, "SE_MIKELIMIT"),
    (11, -1, 4, "SE_SP_WIS"),
    (-1, -1, 2, "SE_MYMIKE"),
    (-1, -1, 2, "SE_YOURMIKE"),
    (-1, -1, 2, "SE_MIKEUSELESS"),
    (-1, -1, 2, "SE_MIKELIMIT"),
];

/// Le son d'un combat : la couche du jeu (`GameSound`), ses pupitres branchés, et ce qu'il
/// faut pour traduire le carnet de chaque tour.
#[derive(Debug, Clone)]
pub struct BattleSound {
    /// La couche du jeu et NitroSystem dessous.
    pub game: GameSound,
    /// Le fil du son de l'ARM7 et la puce, sur leur horloge.
    pub arm7: Arm7,
    /// La musique de l'arène (fiche + `0x70` : `SEQ_BASIC`… ; `STOP` au garage).
    music: String,
    /// Le compteur d'images (`VBlank`) : sert à la règle « une case part au plus une fois par
    /// image ».
    vblank: u32,
}

impl BattleSound {
    /// Le son du jeu sans combat (`--game`) : l'archive son et la table des décibels de
    /// l'ARM9 lues dans la ROM, la table commune branchée, aucun jeu de sons chargé (le premier
    /// `SetLoad` le fait).
    pub fn screens(rom: &Rom) -> Result<Self, AssetError> {
        let sdat: Arc<[u8]> = Arc::from(plain_file(rom, SDAT)?);
        let archive = read_sound_archive(&sdat).map_err(|source| AssetError::Format {
            path: SDAT.to_owned(),
            source,
        })?;
        let samples = Samples::from_sdat(&sdat, &archive)?;
        let arm7 = Arm7::new(DriverTables::from_arm7(rom.arm7_data())?, samples);
        let nitro = Nitro::new(Library::new(sdat)?, arm9_decibels(rom.arm9_data())?);
        let mut game = GameSound::new(nitro);
        // `SoundSetCurrent` vaut 0 au démarrage (relevé : le premier `SoundSetLoad(2)` le lit).
        game.set_current = 0;
        bind_common(&mut game);
        Ok(BattleSound {
            game,
            arm7,
            music: String::new(),
            vblank: 0,
        })
    }

    /// Le son du combat dans l'arène `arena` (`stage001`…), entre les Robos équipés de
    /// `robos` (0 = nous, 1 = l'adversaire) : le son du jeu ([`Self::screens`]), le jeu de sons
    /// du combat, les pupitres branchés ([`Self::bind_battle`]).
    pub fn new(rom: &Rom, robos: [&Loadout; 2], arena: &str) -> Result<Self, AssetError> {
        let mut sound = Self::screens(rom)?;
        // Le chargement des sons du combat (`SoundSetLoad`) règle les 32 groupes à 0x68
        // `[CRA][CONFIRMÉ EXP-057]` (relevés : 32 lignes `nV` de son appelant `0x0203789C`).
        for group in 0..32 {
            sound.game.nitro.set_group_volume(group, 0x68);
        }
        sound.game.set_current = 3;
        sound.bind_battle(rom, robos, arena)?;
        Ok(sound)
    }

    /// Les pupitres d'un combat branchés par nom : ceux des deux Robos (`robos`, dans l'ordre
    /// du carnet) et la table de l'arène `arena` ; la musique de l'arène retenue.
    pub fn bind_battle(
        &mut self,
        rom: &Rom,
        robos: [&Loadout; 2],
        arena: &str,
    ) -> Result<(), AssetError> {
        let game = &mut self.game;
        game.robos.clear();
        // Les pupitres, dans l'ordre des Robos : le n° rendu est celui du carnet.
        for loadout in robos {
            let body: Body = read_sheet(rom, &sheet("body", &loadout.body), BODY_SIZE)?;
            let gun: Gun = read_sheet(rom, &sheet("gun", &loadout.gun), GUN_SIZE)?;
            let bomb: Bomb = read_sheet(rom, &sheet("bomb", &loadout.bomb), BOMB_SIZE)?;
            let pod: Pod = read_sheet(rom, &sheet("pod", &loadout.pod), POD_SIZE)?;
            // `text` coupe chaque nom au premier octet nul ; `map` le fait pour tout un tableau.
            let body = body.sounds.map(|n| text(&n));
            let gun = gun.sounds.map(|n| text(&n));
            let bomb = [text(&bomb.fire_sound), text(&bomb.blast_sound)];
            let pod = [text(&pod.fire_sound), text(&pod.explosion_sound)];
            // `add_robo_named` attend des `&str` : on prête chaque `String`.
            game.add_robo_named(
                body.each_ref().map(String::as_str),
                gun.each_ref().map(String::as_str),
                bomb.each_ref().map(String::as_str),
                pod.each_ref().map(String::as_str),
            );
        }

        // La table de l'arène : la caisse cassée et le bruit du décor viennent de sa fiche.
        let stage: Stage = read_sheet(rom, &sheet("stage", arena), STAGE_SIZE)?;
        game.bind_stage_named([
            &stage.name(StageSlot::BreakSound),
            &stage.name(StageSlot::ArenaSound),
        ]);
        self.music = stage.name(StageSlot::Music);
        Ok(())
    }

    /// `SoundSetLoad(set)` : rien si c'est le jeu chargé ; sinon tout s'arrête, la musique est
    /// oubliée, les 32 groupes à 0x68, et le jeu 2 rebranche la table commune `[CRA][code lu]`.
    // décision : la mémoire son de la console (les tas des groupes, `NNS_SndPlayerCreateHeap`, et
    // le chargement des archives) n'est pas imitée : notre bibliothèque lit tout dans la ROM, sans
    // limite de place, ce qui ne change aucun son joué.
    /// Le son déjà en route (un film relevé depuis une sauvegarde d'état) : le jeu de sons `set`
    /// chargé, `bgm` retenue comme musique en cours (sans la jouer : son début n'est pas relevé) ;
    /// les appels faits pour y arriver oubliés.
    pub fn assume_running(&mut self, set: i32, bgm: i32) {
        self.set_load(set);
        self.game.bgm_current = bgm;
        self.game.take_calls();
    }

    fn set_load(&mut self, set: i32) {
        let game = &mut self.game;
        if game.set_current == set {
            return;
        }
        game.stop_all();
        for group in 0..32 {
            game.nitro.set_group_volume(group, 0x68);
        }
        if set == 2 {
            bind_common(game);
        }
        game.set_current = set;
    }

    /// Amélioration PC (Phase 13) : le volume de la musique et celui des effets, en pour cent
    /// (100 et 100 : le son du jeu, tel quel).
    pub fn set_volumes(&mut self, music: u8, effects: u8) {
        self.arm7.set_volumes(music, effects);
    }

    /// Amélioration PC (Phase 13) : l'interpolation des échantillons dans la puce (éteinte :
    /// la puce de la DS, en escalier) ; allumée, la sortie reste aussi en 16 bits.
    pub fn set_smoothing(&mut self, smoothing: hadron_audio::chip::Smoothing) {
        self.arm7.chip.smoothing = smoothing;
        self.arm7.chip.full_depth = smoothing != hadron_audio::chip::Smoothing::Off;
    }

    /// Un tour du combat (2 images) : les demandes `requests` du carnet (celles de
    /// `Training::sounds`, du lancement, de la fin), dans leur ordre, passées à la couche du
    /// jeu, puis `NNS_SndMain` et son envoi ; les points de son du tour sont ajoutés à `out`.
    pub fn turn(
        &mut self,
        requests: &[SoundRequest],
        out: &mut Vec<[i16; 2]>,
    ) -> Result<(), AssetError> {
        self.turn_frames(requests, FRAMES_PER_TOUR, out)
    }

    /// Un tour du jeu de `frames` images (`FramesSinceLastTick` : 1 ou 2 hors du combat).
    pub fn turn_frames(
        &mut self,
        requests: &[SoundRequest],
        frames: u32,
        out: &mut Vec<[i16; 2]>,
    ) -> Result<(), AssetError> {
        self.vblank += frames;
        self.arm7.run(SEND_AT, out)?;
        self.game.late_tick(frames as i32)?;
        for request in requests {
            self.play(request, frames as i32)?;
        }
        let nitro = &mut self.game.nitro;
        nitro.main(self.arm7.playing());
        // La musique : les lecteurs du groupe 0, celui de `SoundBgmPlay` (amélioration PC,
        // volumes à part ; sans effet sur le son tant que les deux volumes sont à 100).
        self.arm7.set_music_players(nitro.group_players(0));
        let wake = nitro.take_woke();
        for batch in nitro.take_sent() {
            self.arm7.send(batch, false);
        }
        if wake {
            self.arm7.send(Vec::new(), true);
        }
        let tour = u64::from(frames) * FRAME_CYCLES;
        self.arm7.run(tour - SEND_AT, out)?;
        Ok(())
    }

    /// Une demande : la fonction du jeu qui lui répond (`RoboSePlay`, `StageSeStop`…).
    fn play(&mut self, request: &SoundRequest, per_tour: i32) -> Result<(), AssetError> {
        match *request {
            SoundRequest::SetLoad(set) => {
                self.set_load(i32::from(set));
                return Ok(());
            }
            // `SoundBgmStatePop` : le jeu de sons retenu rechargé s'il diffère, puis sa musique.
            SoundRequest::Music(Music::Resume) => {
                let (set, seq) = self.game.bgm_pop();
                self.set_load(set);
                self.game.bgm_play(seq)?;
                return Ok(());
            }
            // Le même dépilement juste après un KO : la musique part en retard.
            SoundRequest::Music(Music::ResumeAfterKo) => {
                let (set, seq) = self.game.bgm_pop();
                self.set_load(set);
                self.game.bgm_play_late(seq);
                return Ok(());
            }
            _ => {}
        }
        // Un bruitage d'un Robo sans pupitre branché (aucun combat monté) : ignoré.
        if let SoundRequest::Play { robo, .. }
        | SoundRequest::Stop { robo, .. }
        | SoundRequest::StopAll { robo, .. } = *request
            && robo >= self.game.robos.len()
        {
            return Ok(());
        }
        let (game, vblank) = (&mut self.game, self.vblank);
        match *request {
            SoundRequest::Play { robo, sound } => {
                game.robo_play(robo, usize::from(sound.case()), vblank)?
            }
            SoundRequest::Stop { robo, sound, fade } => {
                game.robo_stop(robo, usize::from(sound.case()), fade, per_tour)
            }
            SoundRequest::StopAll { robo, sound, fade } => {
                game.robo_stop_archived(robo, usize::from(sound.case()), fade)
            }
            SoundRequest::Stage(sound) => game.stage_play(sound as usize, vblank)?,
            SoundRequest::StageStop { sound, fade } => {
                game.stage_stop(sound as usize, fade, per_tour)
            }
            SoundRequest::Common(sound) => game.common_play(sound as usize, vblank)?,
            SoundRequest::Screen(n) => game.common_play(usize::from(n), vblank)?,
            SoundRequest::ScreenStop { n, fade } => game.common_stop(n.into(), fade, per_tour),
            SoundRequest::Cue { mode, arc, index } => {
                game.cue_play(mode.into(), arc.into(), index.into(), vblank)?
            }
            SoundRequest::Bgm(seq) => game.bgm_play(seq)?,
            SoundRequest::BgmPush => game.bgm_push(),
            SoundRequest::StopEverything => game.stop_all(),
            SoundRequest::EffectsStopFade(fade) => game.effects_stop_fade(fade, per_tour),
            SoundRequest::Named(name) => game.play_sound_a(name.as_str())?,
            SoundRequest::CueIfIdle { mode, arc, index } => {
                if !game.nitro.is_playing_archived(arc.into(), index) {
                    game.cue_play(mode.into(), arc.into(), index.into(), vblank)?
                }
            }
            SoundRequest::CueStop { arc, index } => game.nitro.stop_archived(arc.into(), index, 0),
            SoundRequest::SetLoad(_) => unreachable!("traité plus haut"),
            SoundRequest::Music(music) => match music {
                Music::BattleStart => game.play_sound_a("SEQ_BATTLESTART")?,
                Music::Arena => game.play_sound_a(&self.music)?,
                Music::Stop { fade } => game.bgm_stop(fade),
                Music::Resume | Music::ResumeAfterKo => unreachable!("traité plus haut"),
                Music::Result(end) => game.play_sound_a(match end {
                    EndMusic::Perfect => "seq_battleperfect",
                    EndMusic::Win => "seq_battlewin",
                    EndMusic::Lose => "seq_battlelose",
                    EndMusic::Draw => "seq_battledraw",
                })?,
            },
        }
        Ok(())
    }
}

/// `SoundCommonSeTableBind` : les 71 cases de la table commune reliées par nom.
fn bind_common(game: &mut GameSound) {
    for (case, &(group, priority, arc, name)) in COMMON_TABLE.iter().enumerate() {
        game.bind_by_name(Table::Common, case, group, priority, arc, name);
    }
}

/// Le chemin de la fiche `name` de la famille `family` (`perform/gun/gun001.bin`).
fn sheet(family: &str, name: &str) -> String {
    format!("perform/{family}/{name}.bin")
}
