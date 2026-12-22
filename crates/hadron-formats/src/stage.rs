//! Fiche `perform/stage/*.bin` : une arène (1 928 octets).
//!
//! Description et preuves : `docs/re/formats/perform.md` (fiche `stage`) et EXP-036.
//!
//! Image : la fiche est la page d'une arène dans l'annuaire. Elle commence par dix noms de
//! fichiers (le décor, les collisions, la caméra de l'intro…) ; le reste est encore illisible.

use binrw::binrw;

use crate::text;

/// Taille d'une fiche stage, en octets [CRA][CONFIRMÉ EXP-003] (les 49 fichiers).
pub const STAGE_SIZE: usize = 1928;

/// Une fiche stage.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    /// 0x000 à 0x09F : la table des noms, 10 cases de 16 octets complétées par des `00`
    /// [CRA] (vue dans les 49 fiches, EXP-036) ; rôle de chaque case `[CONFIRMÉ EXP-036]`,
    /// voir [`Stage::name`].
    names: [[u8; 16]; 10],
    /// 0x0A0 : la partition des départs du 2ᵉ bruit de l'arène (case `0x90`) : 24 images du
    /// squelette du décor (20.12), croissantes, −1 après la dernière ; le son part quand
    /// l'image du décor en atteint une (`ArenaAnimStep`) [CRA][code lu ; CONFIRMÉ EXP-057]
    /// (relevé `sound_film.lua`, `stage016`).
    pub decor_sound_starts: [i32; 24],
    /// 0x100 : la partition des arrêts du même bruit (fondu de 15), même forme.
    pub decor_sound_stops: [i32; 24],
    /// 0x160 : les dégâts bruts d'un coup de lave (ou d'acide). L'ouverture du combat
    /// (`0x020E28A4`, `0x020E5DB8`) en recopie les 16 bits du bas dans `+0x3A` de la table
    /// commune du combat (`[combat + 0x9424]`, une copie de `cmn001`), là où le dépôt du coup
    /// les lit (`0x020F987C`) : 100 dans 44 fiches, 3 000 dans `stage042` à `stage046`
    /// [CRA][code lu ; CONFIRMÉ EXP-052] (relevé 1 : −3 058 PV par coup d'acide dans
    /// `stage043`, 3 000 × défense 261 >> 8).
    pub lava_damage: i32,
    /// 0x164 : la vitesse des tapis (`msh_belt`), multipliée par leur direction dans la
    /// poussée du sol (`0x02026790`) : 0,5 dans `stage015` et `stage043`, 2,0 dans `stage024`,
    /// 0,8 dans `stage033`, 0 ailleurs [CRA][CONFIRMÉ EXP-036] (relevé 11 : poussée de 2 048
    /// par pas sur le tapis de `stage015`).
    pub belt_speed: i32,
    /// 0x168, 0x16A : les bornes du balancement du lacet de la caméra, `u16` lus en 16 bits
    /// signés (`UpdateCamera` les prend à `[[objet] + 0x168]`, `+0x16A` : l'objet est cette
    /// fiche) ; (0 ; 0) : le lacet tourne sans fin [CRA][CONFIRMÉ EXP-036] (relevé 3 : les
    /// bornes vues par la caméra du jeu sont celles de la fiche, dans 5 arènes).
    pub yaw_max: u16,
    pub yaw_min: u16,
    /// 0x16C à 0x16F : pas encore décodé.
    unknown_16c: [u8; 4],
    /// 0x170 : sur la glace (objet `msh_ice` touché), la fraction de l'écart d'élan
    /// rattrapée à chaque pas (→ `S + 0x40`, 20.12) : 205 (0,05) dans `stage013`, 4 096
    /// ailleurs ; 0x174 : sur la glace, la gravité de pente (→ `S + 0x64`) : 0 partout
    /// [CRA][CONFIRMÉ EXP-036] (relevé 6 et code lu, `UpdateRobo` `0x020F95E4`).
    pub ice_blend: i32,
    pub ice_slope: i32,
    /// 0x178 : 1 = le combat commence par le lancement depuis le cube ; 0 = les Robos sont
    /// posés sur leurs repères `nul_1p` / `nul_2p` (le garage `stage018` et les combats de
    /// rue : 030, 037, 038, 039, 047, 048) [CRA][CONFIRMÉ EXP-036] (relevé 1 : 12 arènes
    /// jouées depuis le garage, dont 4 prédites ; H-048).
    pub launch: u32,
    /// 0x17C : 1 dans les six combats de rue (030, 037, 038, 039, 047, 048) : caméra du
    /// combat en mode 6 au lieu de 4, inclinaison `0xD00`, pas de vue REAR ; 0 ailleurs
    /// [CRA][CONFIRMÉ EXP-036] (relevés 3 et 4, code lu ; H-050).
    pub street: u32,
    /// 0x180 à 0x183 : pas encore décodé.
    unknown_180: [u8; 4],
    /// 0x184 à 0x1E3 : les quatre lampes de l'arène, lues par `ApplyStageLights`
    /// (`0x020245E8`) à l'ouverture du combat et à chaque pas [CRA][CONFIRMÉ EXP-038] (relevé
    /// `light_probe.lua` : les 24 mots envoyés sont ceux de `stage018` et `stage001`).
    pub lamps: [StageLamp; 4],
    /// 0x1E4 : le nombre de repères de l'IA (`AiFindNearAndEscapeWaypoints`, `DrawArena`) :
    /// 21 dans `stage001`, 18 dans `stage018`, de 12 à 31 ailleurs [CRA][code lu ; CONFIRMÉ
    /// EXP-062] (les distances relevées du cerveau sont celles de ces 21 places).
    pub waypoint_count: i32,
    /// 0x1E8 : l'os des collisions auquel chaque repère est accroché, −1 : aucun (`DrawArena`
    /// fait suivre au repère la matrice de son objet) ; utilisés dans `stage016`, `stage026`,
    /// `stage028` et `stage044` [CRA][code lu].
    pub waypoint_bones: [i8; 32],
    /// 0x208 : la place de base de chaque repère (20.12) [CRA][code lu].
    pub waypoints: [[i32; 3]; 32],
    /// 0x388 : les liaisons entre repères, une matrice 32 × 32 d'octets (lues par
    /// `AiArenaCheckWaypointLinks`, `0x02107F90`) ; asymétrique dans 15 arènes : sens des
    /// lignes et des colonnes `[INCONNU]`. Elle finit au bout de la fiche.
    pub waypoint_links: [[u8; 32]; 32],
}

/// Une lampe de la fiche d'une arène : 24 octets.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageLamp {
    /// La direction, en 20.12, pas encore normalisée (le jeu la normalise avant l'envoi).
    pub direction: [i32; 3],
    /// La couleur : rouge, vert, bleu, de 0 à 31.
    pub color: [i32; 3],
}

/// Les cases de la table des noms, dans l'ordre de la fiche `[CONFIRMÉ EXP-036]` (rôles
/// déduits des noms et des chargements vus par EXP-014). `#[repr(usize)]` : chaque variante
/// vaut son numéro de case, comme un `enum class : size_t` en C++.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum StageSlot {
    /// `BG_stageNNN` : le fond 2D.
    Background,
    /// `stageNNN` : le décor affiché.
    Model,
    /// `stageNNN_HIT` : les collisions.
    Collision,
    /// `stageNNN_BEG` : la caméra de l'intro (EXP-034, palier 5).
    Intro,
    /// `stageNNN_WIN` : le rail de la caméra de la victoire (EXP-041, `[CRA][CONFIRMÉ]` pour
    /// `stage001`).
    Victory,
    /// `stageXXX_DOW`, le même partout : le rail de la caméra de la défaite (EXP-041,
    /// `[CRA][CONFIRMÉ]` pour `stage001`).
    Down,
    /// `stageKIBAKO` ou `stageICE` : la caisse.
    Crate,
    /// `SEQ_…` : la musique.
    Music,
    /// `SE_BREAKBOX` ou `SE_BREAKICE` : le bruit de la caisse cassée.
    BreakSound,
    /// Un 2ᵉ bruit propre à l'arène (`SE_FIREPILLAR`…), souvent vide.
    ArenaSound,
}

impl StageSlot {
    /// Les dix cases, dans l'ordre de la fiche.
    pub const ALL: [StageSlot; 10] = [
        StageSlot::Background,
        StageSlot::Model,
        StageSlot::Collision,
        StageSlot::Intro,
        StageSlot::Victory,
        StageSlot::Down,
        StageSlot::Crate,
        StageSlot::Music,
        StageSlot::BreakSound,
        StageSlot::ArenaSound,
    ];
}

impl Stage {
    /// Le nom rangé dans la case `slot`, sans les `00` de remplissage (vide si la case l'est).
    pub fn name(&self, slot: StageSlot) -> String {
        // `slot as usize` : le numéro de la case, grâce à `#[repr(usize)]`.
        text(&self.names[slot as usize])
    }
}
