//! Le carnet des sons : les bruitages que le combat **demande** à chaque pas (Phase 9,
//! sous-étape 6, EXP-057, palier 2 ; [sound.md]).
//!
//! Image : chaque Robo a un pupitre de 31 boutons (les cases). Quand il se passe quelque chose
//! d'audible (une salve part, une balle frappe le mur…), le jeu appuie sur un bouton du pupitre
//! du Robo concerné. La simulation note seulement **quel bouton, de quel Robo, dans quel
//! ordre** ; quel son est branché derrière chaque bouton (le nom lu dans les fiches) et ce que
//! le pilote en fait, c'est l'affaire du son, pas de la simulation (ADR-0001).
//!
//! Ce que fait le jeu `[CRA][code lu, EXP-057]` : `RoboSeTableCreate` (`0x0203590C`) branche
//! les 31 poignées ; `RoboSePlay(table, case)` (`0x02035894`) appuie sur une case. Les cases
//! 11, 16 et 25 ne sont jamais branchées : le jeu y appuie (16 dans `UpdateRobo`, 25 dans
//! `UpdateBomb`) sans que rien ne parte ; elles ne sont pas dans [`RoboSound`].
//!
//! [sound.md]: ../../../docs/re/systems/sound.md

use crate::gun::GunSound;

/// Une case du pupitre d'un Robo (`RoboSeTableCreate`) ; la valeur est le numéro de la case.
/// Les noms entre parenthèses sont ceux du catalogue du son, ou la fiche qui donne le nom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoboSound {
    /// `SE_CANO_ROT_L`.
    CannonTurnLow = 0,
    /// `SE_CANO_ROT_H`.
    CannonTurnHigh = 1,
    /// `SE_CANO_BOU`.
    CannonBounce = 2,
    /// `SE_CANO_TRA`.
    CannonTravel = 3,
    /// `SE_BODYPULL_S`.
    BodyPullShort = 4,
    /// `SE_BODYPULL_L`.
    BodyPullLong = 5,
    /// `SE_LAND_L`.
    LandHeavy = 6,
    /// `SE_LAND_S`.
    LandLight = 7,
    /// Le 1ᵉʳ son de la fiche du corps (`+0xE4`).
    Body0 = 8,
    /// Le 2ᵉ son de la fiche du corps (`+0x104`).
    Body1 = 9,
    /// Le 3ᵉ son de la fiche du corps (`+0x124`).
    Body2 = 10,
    /// `SE_HIT_ROBO_MAG`.
    HitRoboMag = 12,
    /// Le 4ᵉ son de la fiche du corps (`+0x144`).
    Body3 = 13,
    /// Le 5ᵉ son de la fiche du corps (`+0x164`).
    Body4 = 14,
    /// Le 3ᵉ son de la fiche du corps encore (`+0x124`), par une seconde poignée.
    Body2Again = 15,
    /// `SE_SOULBOOST1`.
    SoulBoost = 17,
    /// Le 1ᵉʳ son de la fiche du pistolet (`+0x5C`) : chaque salve.
    GunVolley = 18,
    /// Le 2ᵉ son de la fiche du pistolet (`+0x7C`) : le début de la phase `sound_phase`.
    GunPhase = 19,
    /// `SE_HIT_GUN_WAL` : une balle contre le décor.
    GunHitWall = 20,
    /// `SE_HIT_GUN_ROBO` : une balle qui touche.
    GunHitRobo = 21,
    /// `SE_HIT_GUN_MUTEKI` : une balle qui touche un Robo qui ne prend pas les coups.
    GunHitGuarded = 22,
    /// `SE_OVERLOAD`.
    Overload = 23,
    /// Le 1ᵉʳ son de la fiche de la bombe (`+0x50`, `SE_BOMBFIRE`…).
    BombFire = 24,
    /// Le 2ᵉ son de la fiche de la bombe (`+0x70`, `SE_EXPLO_N`…).
    BombBlast = 26,
    /// `SE_BOMBCUR`.
    BombCursor = 27,
    /// Le 1ᵉʳ son de la fiche du pod (`+0x60`).
    PodFire = 28,
    /// `SE_HIT_POD_WAL`.
    PodHitWall = 29,
    /// Le 2ᵉ son de la fiche du pod (`+0x80`).
    Pod1 = 30,
}

impl RoboSound {
    /// Toutes les cases branchées, dans l'ordre de leur numéro.
    pub const ALL: [RoboSound; 28] = [
        RoboSound::CannonTurnLow,
        RoboSound::CannonTurnHigh,
        RoboSound::CannonBounce,
        RoboSound::CannonTravel,
        RoboSound::BodyPullShort,
        RoboSound::BodyPullLong,
        RoboSound::LandHeavy,
        RoboSound::LandLight,
        RoboSound::Body0,
        RoboSound::Body1,
        RoboSound::Body2,
        RoboSound::HitRoboMag,
        RoboSound::Body3,
        RoboSound::Body4,
        RoboSound::Body2Again,
        RoboSound::SoulBoost,
        RoboSound::GunVolley,
        RoboSound::GunPhase,
        RoboSound::GunHitWall,
        RoboSound::GunHitRobo,
        RoboSound::GunHitGuarded,
        RoboSound::Overload,
        RoboSound::BombFire,
        RoboSound::BombBlast,
        RoboSound::BombCursor,
        RoboSound::PodFire,
        RoboSound::PodHitWall,
        RoboSound::Pod1,
    ];

    /// Le numéro de la case (`r1` de `RoboSePlay`).
    pub fn case(self) -> u8 {
        // Une énumération sans données se convertit en son numéro avec `as`.
        self as u8
    }

    /// La case de numéro `case` ; `None` pour les cases jamais branchées (11, 16, 25) et
    /// au-delà de 30.
    pub fn from_case(case: u8) -> Option<RoboSound> {
        Self::ALL.into_iter().find(|s| s.case() == case)
    }
}

impl StageSound {
    /// La case de numéro `case` de la table de l'arène (0 à 7).
    pub fn from_case(case: u8) -> Option<StageSound> {
        use StageSound::*;
        [
            Pose, CursorMove, Decide, Cancel, AlertTime, CannonFire, BreakBox, Decor,
        ]
        .into_iter()
        .find(|&s| s as u8 == case)
    }
}

/// Une case de la table des 8 sons de l'arène (`StageSeTableCreate`, `0x0203568C`) ; la valeur
/// est le numéro de la case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StageSound {
    /// `SE_POSE`.
    Pose = 0,
    /// `SE_CURMOV`.
    CursorMove = 1,
    /// `SE_DECIDE`.
    Decide = 2,
    /// `SE_CANCEL`.
    Cancel = 3,
    /// `SE_ALERT_TIME` : les 10 dernières secondes.
    AlertTime = 4,
    /// `SE_CANO_FIRE` : le tir du canon.
    CannonFire = 5,
    /// La caisse qui casse (fiche d'arène + 0x80).
    BreakBox = 6,
    /// Le son du décor (fiche d'arène + 0x90).
    Decor = 7,
}

/// Une demande du pas, dans l'ordre du jeu. `robo` : 0 = nous, 1 = l'adversaire (le pupitre
/// visé, pas forcément celui du Robo qui agit).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundRequest {
    /// Jouer une case d'un pupitre (`RoboSePlay`).
    Play { robo: usize, sound: RoboSound },
    /// Arrêter la poignée d'une case, avec un fondu de `fade` (`RoboSeStop`).
    Stop {
        robo: usize,
        sound: RoboSound,
        fade: i32,
    },
    /// Arrêter **toutes** les séquences de l'archive et du rang d'une case, avec un fondu
    /// (`RoboSeStopArc`).
    StopAll {
        robo: usize,
        sound: RoboSound,
        fade: i32,
    },
    /// Jouer une case de la table de l'arène (`StageSePlay`).
    Stage(StageSound),
    /// Arrêter une case de la table de l'arène, avec un fondu (`StageSeStop`).
    StageStop { sound: StageSound, fade: i32 },
    /// Une musique (`PlaySoundA`, sur le lecteur 0 : elle remplace la précédente).
    Music(Music),
    /// Un son de la table commune des écrans (`SoundCommonSePlay`).
    Common(CommonSound),
    /// Un son de la table commune par son numéro (`SoundCommonSePlay(1, n)`, 0 à 70) : ceux
    /// que rendent les écrans (`sounds: Vec<u8>` de leurs tours).
    Screen(u8),
    /// Un son rythmé (`SoundCuePlay(mode, archive, rang)`) : les pas sur la carte, la page qui
    /// tourne dans Notes, l'appui sur l'écran-titre.
    Cue { mode: u8, arc: u8, index: u16 },
    /// Une musique par son numéro de séquence (`SoundBgmPlay`) ; −1 arrête la musique.
    Bgm(i32),
    /// La musique en cours mise de côté (`SoundBgmStatePush`) ; `Music::Resume` la reprend.
    BgmPush,
    /// Un jeu de sons (`SoundSetLoad` : 2 les écrans, 3 le combat, 4 les films) ; s'il change,
    /// tout s'arrête.
    SetLoad(u8),
    /// Tout s'arrête (`SoundStopAll`).
    StopEverything,
    /// Les bruitages (groupes 10 et 11) arrêtés avec un fondu de `fade` images
    /// (`SoundBgmPlayersStopFade`).
    EffectsStopFade(i32),
    /// Une musique par son nom (`PlaySoundA` : `STOP` l'arrête, un nom inconnu ou vide ne fait
    /// rien) : celle des maquettes du Garage.
    Named(SeqName),
    /// Un son commun arrêté, avec un fondu de `fade` images (`CommonSeStop(n, fade)`) : les sons
    /// de la caméra de *Diorama*, qui bouclent.
    ScreenStop { n: u8, fade: i32 },
    /// Un son rythmé seulement si la séquence ne joue pas déjà (`SoundSeqArcIsPlaying`, puis
    /// `SoundCuePlay`) : la seconde voie d'ambiance d'une maquette.
    CueIfIdle { mode: u8, arc: u8, index: u16 },
    /// Les séquences `index` de l'archive `arc` arrêtées tout de suite
    /// (`NNS_SndPlayerStopSeqBySeqArcIdx(arc, index, 0)`) : un son d'un film.
    CueStop { arc: u8, index: u16 },
}

/// Un nom de séquence (16 octets au plus, comme dans les fiches), gardé tel quel pour que
/// [`SoundRequest`] reste une valeur simple à copier.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SeqName([u8; 16]);

impl SeqName {
    /// Le nom `name`, coupé à 16 octets.
    pub fn new(name: &str) -> Self {
        let mut bytes = [0; 16];
        let n = name.len().min(16);
        bytes[..n].copy_from_slice(&name.as_bytes()[..n]);
        Self(bytes)
    }

    pub fn as_str(&self) -> &str {
        let n = self.0.iter().position(|&b| b == 0).unwrap_or(16);
        std::str::from_utf8(&self.0[..n]).unwrap_or("")
    }
}

impl std::fmt::Debug for SeqName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

/// Le pas sur la carte : `SoundCuePlay(1, 1, 0x1A)` (`AdvLeaderFootstepSe`).
pub const FOOTSTEP: SoundRequest = SoundRequest::Cue {
    mode: 1,
    arc: 1,
    index: 0x1A,
};

/// Les sons de la table commune des écrans (`SoundCommonSeTableBind`, 71 poignées) que joue la
/// fin du combat ; la valeur est le numéro de la poignée.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommonSound {
    /// `SE_DECIDEB` : A qui valide.
    DecideB = 7,
    /// `SE_INPUT` : une rangée du tableau des résultats.
    Input = 0x0F,
    /// `SE_COUNT` : un tour du comptage.
    Count = 0x14,
    /// `SE_LEVELUP` : la mention « PERFECT ».
    LevelUp = 0x16,
    /// La poignée 0x26 : les deux grands mots « MISSION COMPLETE »
    /// (`EndPanelMissionWordsShow`) `[CRA][code lu]`.
    MissionComplete = 0x26,
    /// La poignée 0x45 (reliée à `SE_MIKEUSELESS`) : la mention « Illegal Parts Used »
    /// `[CRA][code lu, jamais relevé]` et les deux grands mots « MISSION FAILED »
    /// (`EndPanelMissionWordsShow`) `[CRA][code lu]`.
    Useless = 0x45,
}

/// La musique du résultat (`EndSceneMain`, `0x0200CB8C`…) : `seq_battleperfect` (gagné avec
/// 1 000 PV), `seq_battlewin`, `seq_battlelose`, `seq_battledraw`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndMusic {
    Perfect,
    Win,
    Lose,
    Draw,
}

impl EndMusic {
    /// La musique du verdict `verdict`, nos PV sur 1 000 étant `hp_1000`.
    pub fn of(verdict: crate::bout::Verdict, hp_1000: i32) -> Self {
        use crate::bout::Verdict;
        match verdict {
            Verdict::Win if hp_1000 == 1000 => EndMusic::Perfect,
            Verdict::Win => EndMusic::Win,
            Verdict::Loss => EndMusic::Lose,
            Verdict::Draw => EndMusic::Draw,
        }
    }
}

/// Les musiques du combat, nommées par leur rôle : le nom de la séquence est lu ailleurs
/// (la fiche d'arène pour [`Music::Arena`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Music {
    /// `SEQ_BATTLESTART`, juste avant le premier tour du combat (`0x020E63BC`, sauf modes 2 et
    /// 9).
    BattleStart,
    /// La musique de l'arène (fiche + 0x70 : `SEQ_BASIC`…), au tir du canon (`PhaseCannon`,
    /// `0x020E8BD8`).
    Arena,
    /// La musique arrêtée, avec un fondu de `fade` (`SoundBgmStop`) : `0x20` au KO.
    Stop { fade: i32 },
    /// La musique mise de côté qui revient (`SoundBgmStatePop`).
    Resume,
    /// Le même dépilement, de la musique d'avant le combat, 12 images après le verdict : dans le
    /// jeu, la séquence met plus longtemps à partir que les 12 images avant son arrêt, et ne
    /// s'entend pas `[CRA][CONFIRMÉ EXP-073 : la puce du relevé du son du jour 1]`.
    ResumeAfterKo,
    /// La musique du résultat.
    Result(EndMusic),
}

/// Ajoute à `book` les sons `sounds` joués sur le pupitre du Robo `robo`, dans leur ordre.
pub fn request_sounds(
    book: &mut Vec<SoundRequest>,
    robo: usize,
    sounds: impl IntoIterator<Item = RoboSound>,
) {
    book.extend(
        sounds
            .into_iter()
            .map(|sound| SoundRequest::Play { robo, sound }),
    );
}

/// Ajoute à `book` les sons du pistolet du Robo `robo`, dans leur ordre : les cases de son
/// pupitre, et les caisses cassées (table de l'arène).
pub fn request_gun_sounds(book: &mut Vec<SoundRequest>, robo: usize, sounds: &[GunSound]) {
    book.extend(sounds.iter().map(|&sound| match sound {
        GunSound::Robo(sound) => SoundRequest::Play { robo, sound },
        GunSound::CrateBroken => SoundRequest::Stage(StageSound::BreakBox),
    }));
}

/// Les sons de l'`UpdateRobo` d'un Robo, dans l'ordre du jeu : `machine` (ceux de la machine à
/// états, [`crate::walk::Mover::sounds`]) et le son de pas de l'animation
/// ([`crate::animation::Animator::footstep`]). Dans le jeu, le pas (`0x020F5808`) vient après
/// l'atterrissage (`0x020F5254`, `0x020F5270`, tout au début) et avant tous les autres.
pub fn robo_sounds(machine: StepSounds, footstep: bool) -> Vec<RoboSound> {
    let landing = |s: &RoboSound| matches!(s, RoboSound::LandHeavy | RoboSound::LandLight);
    machine
        .iter()
        .filter(landing)
        .chain(footstep.then_some(RoboSound::Body0))
        .chain(machine.iter().filter(|s| !landing(s)))
        .collect()
}

/// Les sons demandés pendant un pas, dans l'ordre : une liste de taille fixe, pour que l'état
/// qui la porte ([`crate::walk::Mover`], [`crate::animation::Animator`],
/// [`crate::ending::Finale`]) reste `Copy` (un `Vec` ne l'est pas : le copier demande
/// d'allouer). `T` : ce qui est noté (une case du pupitre, par défaut).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StepSounds<T: Copy = RoboSound> {
    list: [Option<T>; STEP_SOUNDS],
}

/// La place d'une [`StepSounds`] : plus qu'un pas n'en demande (2 dans les relevés).
const STEP_SOUNDS: usize = 6;

impl<T: Copy> Default for StepSounds<T> {
    fn default() -> Self {
        Self {
            list: [None; STEP_SOUNDS],
        }
    }
}

impl<T: Copy> StepSounds<T> {
    /// Ajoute `sound` à la suite.
    pub fn push(&mut self, sound: T) {
        let free = self.list.iter_mut().find(|s| s.is_none());
        *free.expect("trop de sons dans un pas") = Some(sound);
    }

    /// Les sons, dans l'ordre.
    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        // `flatten` saute les cases vides (`None`) et ouvre les pleines.
        self.list.iter().flatten().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'ordre de l'`UpdateRobo` : l'atterrissage, le pas, puis le reste (ici le saut).
    #[test]
    fn every_bound_case_is_found_by_its_number() {
        for sound in RoboSound::ALL {
            assert_eq!(RoboSound::from_case(sound.case()), Some(sound));
        }
        for unbound in [11, 16, 25, 31] {
            assert_eq!(RoboSound::from_case(unbound), None);
        }
        assert_eq!(StageSound::from_case(6), Some(StageSound::BreakBox));
        assert_eq!(StageSound::from_case(8), None);
    }

    #[test]
    fn the_footstep_comes_after_the_landing() {
        let mut machine = StepSounds::default();
        machine.push(RoboSound::LandLight);
        machine.push(RoboSound::Body1);
        assert_eq!(
            robo_sounds(machine, true),
            [RoboSound::LandLight, RoboSound::Body0, RoboSound::Body1]
        );
        assert_eq!(robo_sounds(StepSounds::default(), false), []);
    }
}
